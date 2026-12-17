import { test } from "node:test";
import assert from "node:assert/strict";
import { bytesOf, hexRow, isTextName, legacyFileKey, offsetDigits, parseLegacyFileKey, sameLegacyFile, textLanguage } from "../../src/features/legacy/text.ts";

test("the text kinds open as text, by extension in any case", () => {
  for (const name of ["notice.txt", "CONFIG.INI", "Data\\World\\WorldMap.cfg", "a/b.XML", "x.fx", "Lua\\x.lua"]) assert.ok(isTextName(name), name);
  for (const name of ["x.dds", "txt", ".txt", "x.txt.bak", "data.sah", "x.SData", "dir.txt\\x"]) assert.ok(!isTextName(name), name);
});

test("settings files are highlighted as ini, XML as XML, the rest as plain text", () => {
  assert.equal(textLanguage("CONFIG.INI"), "ini");
  assert.equal(textLanguage("WorldMap.cfg"), "ini");
  assert.equal(textLanguage("Data\\x.Xml"), "xml");
  assert.equal(textLanguage("sysmsg-uni.txt"), "text");
  assert.equal(textLanguage("shader.fx"), "text");
});

test("one tab per file and view: an entry, a root file in any case, text or hex", () => {
  assert.equal(legacyFileKey(3, { entry: 12 }, false), "legacy:3:text:e12");
  assert.equal(legacyFileKey(3, { entry: 12 }, true), "legacy:3:hex:e12");
  assert.ok(sameLegacyFile(legacyFileKey(3, { root: "CONFIG.INI" }, false), legacyFileKey(3, { root: "config.ini" }, false)));
  assert.ok(!sameLegacyFile(legacyFileKey(3, { entry: 12 }, false), legacyFileKey(4, { entry: 12 }, false)));
  assert.ok(!sameLegacyFile(legacyFileKey(3, { entry: 1 }, false), legacyFileKey(3, { entry: 12 }, false)));
});

test("a tab's key gives back its client, file and view, a name beside data.sah in its own case", () => {
  for (const [at, hex] of [[{ entry: 0 }, false], [{ entry: 4711 }, true], [{ root: "CONFIG.INI" }, false], [{ root: "a b:c.txt" }, true]] as const)
    assert.deepEqual(parseLegacyFileKey(legacyFileKey(7, at, hex)), { archiveId: 7, at, hex });
  for (const key of ["archive:7", "legacy:7:text:", "legacy:x:text:e1", "legacy:7:raw:e1", "asset:7:1"]) assert.equal(parseLegacyFileKey(key), null, key);
});

test("a hex row shows the offset, the bytes with a gap after the eighth, and printable ASCII", () => {
  const bytes = bytesOf("48656c6c6f0d0a00ff7e20414243444546");
  assert.equal(bytes.length, 17);
  const row = hexRow(0x10, bytes.subarray(0, 16), offsetDigits(17));
  assert.deepEqual(row, {
    offset: "00000010",
    hex: "48 65 6C 6C 6F 0D 0A 00  FF 7E 20 41 42 43 44 45",
    text: "Hello....~ ABCDE",
  });
  // A last row shorter than eight bytes has no gap.
  assert.deepEqual(hexRow(0x20, bytesOf("4142"), 8), { offset: "00000020", hex: "41 42", text: "AB" });
});

test("an offset takes eight hex digits, more for a file past 4 GiB", () => {
  assert.equal(offsetDigits(0), 8);
  assert.equal(offsetDigits(0x1_0000_0000), 8);
  assert.equal(offsetDigits(0x1_0000_0001), 9);
});
