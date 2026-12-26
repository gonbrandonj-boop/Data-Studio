// The channels shown on the texture page and the picture exported from it (v31 TEX-004, TEX-006): one rule for the
// view and for the engine's export, so a PNG made with a channel alone is the grey plane that was on screen.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { greyOf, planeSuffix, planeWords, planesOf } from "../../src/features/texture/planeRules.ts";

const all = { r: true, g: true, b: true, a: true };
const only = (k: "r" | "g" | "b" | "a") => ({ r: false, g: false, b: false, a: false, [k]: true });

test("one colour alone without alpha, or alpha alone, is shown as grey", () => {
  assert.equal(greyOf(all), -1);
  assert.equal(greyOf(only("r")), 0);
  assert.equal(greyOf(only("g")), 1);
  assert.equal(greyOf(only("b")), 2);
  assert.equal(greyOf(only("a")), 3);
  assert.equal(greyOf({ ...only("r"), a: true }), -1, "red with alpha stays red");
  assert.equal(greyOf({ ...all, a: false }), -1);
  assert.equal(greyOf({ r: false, g: false, b: false, a: false }), -1);
});

test("an export is told the channels only when not all four are shown, and its file says which", () => {
  assert.equal(planesOf(all), null, "the level's own pixels");
  assert.deepEqual(planesOf({ ...all, a: false }), [true, true, true, false]);
  assert.equal(planeSuffix(all), "");
  assert.equal(planeSuffix(only("r")), "-red");
  assert.equal(planeSuffix(only("a")), "-alpha");
  assert.equal(planeSuffix({ ...all, a: false }), "-rgb");
  assert.equal(planeSuffix({ r: true, g: false, b: false, a: true }), "-ra");
  assert.equal(planeSuffix({ r: false, g: false, b: false, a: false }), "-none");
  assert.equal(planeWords(all), "");
  assert.equal(planeWords(only("g")), "the green channel alone, as grey");
  assert.equal(planeWords({ ...all, a: false }), "the channels red, green, blue");
  assert.equal(planeWords({ r: false, g: false, b: false, a: false }), "no channel");
});

test("the view, the export and the engine follow the one rule; a backdrop is never part of an export", () => {
  const editor = readFileSync(new URL("../../src/features/TextureEditor.tsx", import.meta.url), "utf8");
  const engine = readFileSync(new URL("../../src-tauri/src/commands/texture_part.rs", import.meta.url), "utf8");
  const command = readFileSync(new URL("../../src-tauri/src/commands/textures.rs", import.meta.url), "utf8");
  assert.match(editor, /const grey = greyOf\(ch\);/, "the view's grey plane is the rule's");
  assert.match(editor, /api\.textureExport\(info\.textureId, side === "replacement", n, file, null, planesOf\(ch\)\)/);
  assert.match(editor, /`\$\{base\}\$\{n > 0 \? `-mip\$\{n\}` : ""\}\$\{planeSuffix\(ch\)\}\.png`/);
  // The engine's half of the rule, in its own words (its own test runs the nine cases).
  assert.match(engine, /\(1, false\) => Some\(if r \{\s*0\s*\} else if g \{\s*1\s*\} else \{\s*2\s*\}\),\s*\(0, true\) => Some\(3\),/);
  assert.match(command, /if let Some\(shown\) = shown \{\s*super::texture_part::planes\(&mut rgba, shown\);/);
  // Four backdrops, the page's own surface among them; none reaches the engine.
  assert.match(editor, /type Background = "checker" \| "canvas" \| "black" \| "white";/);
  assert.match(editor, /if \(background !== "canvas"\) \{/);
  assert.doesNotMatch(command, /background|checker/i);
});
