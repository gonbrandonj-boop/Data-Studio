import { test } from "node:test";
import { StringStream } from "@codemirror/language";
import { hlsl } from "../../src/components/hlslMode.ts";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { bytesOf, hexRow, isTextName, jsonProblem, legacyFileKey, offsetDigits, parseLegacyFileKey, problemWords, sameLegacyFile, textLanguage, xmlProblemOf } from "../../src/features/legacy/text.ts";

test("the text kinds open as text, by extension in any case", () => {
  for (const name of ["notice.txt", "CONFIG.INI", "Data\\World\\WorldMap.cfg", "a/b.XML", "x.fx", "Lua\\x.lua", "Data\\list.JSON", "make.sql"]) assert.ok(isTextName(name), name);
  for (const name of ["x.dds", "txt", ".txt", "x.txt.bak", "data.sah", "x.SData", "dir.txt\\x"]) assert.ok(!isTextName(name), name);
});

test("JSON, Lua, SQL and shader files are highlighted as what they are", () => {
  assert.equal(textLanguage("Data\\list.JSON"), "json");
  assert.equal(textLanguage("Lua\\x.lua"), "lua");
  assert.equal(textLanguage("make.sql"), "sql");
  assert.equal(textLanguage("shader.fx"), "fx");
  const editor = readFileSync("src/components/CodeEditor.tsx", "utf8");
  for (const mode of ['case "lua":\n      return StreamLanguage.define(lua);', 'case "sql":\n      return StreamLanguage.define(msSQL);', 'case "fx":\n      return StreamLanguage.define(hlsl);']) assert.ok(editor.includes(mode), mode);
});

test("a shader file is coloured by Direct3D's words, not GLSL's", () => {
  const kinds = (source: string): string[] => {
    const state = hlsl.startState!(2);
    const stream = new StringStream(source, 2, 2);
    const out: string[] = [];
    while (!stream.eol()) {
      stream.start = stream.pos;
      const kind = hlsl.token(stream, state);
      if (kind) out.push(`${kind}:${stream.current()}`);
    }
    return out;
  };
  assert.deepEqual(kinds("float4x4 world;"), ["type:float4x4", "variable:world"]);
  assert.deepEqual(kinds("return mul(p, world); // out").slice(0, 2), ["keyword:return", "builtin:mul"]);
  assert.ok(kinds("technique T { pass P0 { } }").includes("keyword:technique"));
  assert.ok(kinds("sampler2D s; half3 c = tex2D(s, uv).rgb;").includes("builtin:tex2D"));
  // The editor gives a type and a built-in function a colour of their own.
  assert.match(readFileSync("src/components/CodeEditor.tsx", "utf8"), /tag: \[t\.typeName, t\.standard\(t\.variableName\), t\.standard\(t\.name\)\], color:/);
});

test("JSON that does not parse names its line, and JSON that does says nothing", () => {
  for (const good of ['{"a": [1, 2], "b": null}', " [ ] ", '{"s": "a\\n\\u00e9\\"", "n": -1.5e+3, "t": true, "o": {}}', "0", '""']) {
    assert.equal(jsonProblem(good), null, good);
    JSON.parse(good);
  }
  const at = (text: string) => jsonProblem(text);
  assert.deepEqual(at('{\n  "a": 1,\n  "b": \n}\n\n'), { line: 4, message: '"}" does not start a value' });
  assert.deepEqual(at('{\n "a": 1 "b": 2\n}\n\n'), { line: 2, message: "A comma or } is expected here" });
  assert.deepEqual(at("[1,\n2,,\n3]\n\n"), { line: 2, message: '"," does not start a value' });
  assert.deepEqual(at(""), { line: 1, message: "The text ends where a value is expected" });
  assert.deepEqual(at('{\n"a": "x\ny"}'), { line: 2, message: "A line break or a control character stands inside a text in quotes" });
  assert.deepEqual(at('{\n\n a: 1}'), { line: 3, message: "A name in double quotes is expected here" });
  assert.deepEqual(at('{"a" 1}'), { line: 1, message: "A colon is expected after the name" });
  assert.deepEqual(at('["a\\x"]'), { line: 1, message: "A backslash is followed by something it cannot escape" });
  assert.deepEqual(at('[1]\n\n[2]'), { line: 3, message: "Text follows the end of the value" });
  assert.deepEqual(at('["open'), { line: 1, message: "A text in quotes is not closed" });
  // Every one of these the browser's own parser refuses too.
  for (const bad of ["01", "[1,]", "{,}", "tru", "'a'", "+1", "1.", ".5", "[1 2]", "nulll"]) {
    assert.ok(jsonProblem(bad), bad);
    assert.throws(() => JSON.parse(bad), bad);
  }
  assert.equal(jsonProblem(`${"[".repeat(2100)}${"]".repeat(2100)}`)?.message, "Nested deeper than 2000 levels");
  assert.deepEqual(problemWords("json", { line: 4, message: "Unexpected token" }).text, "Not valid JSON: line 4");
});

test("an XML parser's error becomes a line and its words; no error is no problem", () => {
  assert.equal(xmlProblemOf(null), null);
  assert.equal(xmlProblemOf(""), null);
  const said = "This page contains the following errors:error on line 3 at column 8: Opening and ending tag mismatch: a line 2 and b\nBelow is a rendering of the page up to the first error.";
  assert.deepEqual(xmlProblemOf(said), { line: 3, message: "Opening and ending tag mismatch: a line 2 and b" });
  assert.deepEqual(xmlProblemOf("something else"), { line: 1, message: "something else" });
  const words = problemWords("xml", { line: 3, message: "Opening and ending tag mismatch" });
  assert.equal(words.text, "Not well-formed XML: line 3");
  assert.match(words.title, /still saved as you typed it/);
});

test("the editor shows the changes against the file as read, with Put back, and never blocks a save on a parse", () => {
  const page = readFileSync("src/features/legacy/TextEditor.tsx", "utf8");
  assert.match(page, /against=\{changes \? base\.text : null\}/);
  assert.ok(!/disabled=\{[^}]*problem/.test(page), "a text that does not parse is still saved");
  const editor = readFileSync("src/components/CodeEditor.tsx", "utf8");
  assert.match(editor, /unifiedMergeView\(\{ original, mergeControls: chunkButton, syntaxHighlightDeletions: false \}\)/);
  assert.match(editor, /button\.textContent = "Put back";/);
});

test("settings files are highlighted as ini, XML as XML, the rest as plain text", () => {
  assert.equal(textLanguage("CONFIG.INI"), "ini");
  assert.equal(textLanguage("WorldMap.cfg"), "ini");
  assert.equal(textLanguage("Data\\x.Xml"), "xml");
  assert.equal(textLanguage("sysmsg-uni.txt"), "text");
  assert.equal(textLanguage("notes"), "text");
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
