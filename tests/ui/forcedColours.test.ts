// Windows contrast themes: the system paints its own colours over the studio's, so what is chosen must say so by the
// system's own selection pair and the focus ring by another colour than the selection's.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const css = readFileSync(new URL("../../src/styles/studio.css", import.meta.url), "utf8");
const at = css.indexOf("@media (forced-colors: active)");
const block = at < 0 ? "" : css.slice(at);

test("the studio has one forced-colours block, outside every layer, after all its other rules", () => {
  assert.ok(at > 0, "studio.css holds a forced-colours block");
  assert.equal(css.indexOf("@media (forced-colors: active)", at + 1), -1, "one block, not several");
  // Outside a layer it holds over the layered rules and the utilities: the braces before it are all closed.
  const before = css.slice(0, at).replace(/\/\*[\s\S]*?\*\//g, "");
  assert.equal(before.split("{").length, before.split("}").length, "no rule or layer is open where the block starts");
  // After all the other rules: the block closes the file, so no later rule of the same weight can undo it.
  const rest = block.replace(/\/\*[\s\S]*?\*\//g, "");
  let depth = 0, end = -1;
  for (let i = rest.indexOf("{"); i < rest.length; i++) {
    if (rest[i] === "{") depth++;
    if (rest[i] === "}" && --depth === 0) { end = i; break; }
  }
  assert.ok(end > 0, "the block closes");
  assert.equal(rest.slice(end + 1).trim(), "", "nothing stands after the block");
});

test("what is chosen, pressed or current takes the system's selection pair, with its own gradient gone", () => {
  for (const state of ['[aria-selected="true"]', '[aria-pressed="true"]', '[aria-current]:not([aria-current="false"])', '[role="switch"][aria-checked="true"]']) assert.ok(block.includes(state), state);
  assert.match(block, /forced-color-adjust: none;\s*background-color: Highlight !important;\s*color: HighlightText !important;/);
  assert.match(block, /background-image: none !important;/);
});

test("a bar that measures keeps a colour of the system's on the two compare pages, and the value under the models an edge", () => {
  assert.match(block, /\.values-bar,\s*\.values-track > \*,\s*\.pair-bar \{\s*forced-color-adjust: none;\s*background: CanvasText !important;/);
  assert.match(block, /\.values-track,\s*\.values-rail,\s*\.pair-track \{\s*forced-color-adjust: none;\s*background: GrayText !important;/);
  // The two long bars under the models stand on a rail of their own name, so the whole length is seen there too.
  const page = readFileSync("src/features/record/ValuesPage.tsx", "utf8");
  assert.equal(page.match(/className="values-rail flex h-1 /g)?.length, 2);
  assert.match(block, /\.values-line\[data-spot\] \{\s*outline: 1px solid Highlight;/);
});

test("the focus ring is the text's colour, never the selection's, and the lit button has an edge", () => {
  assert.match(block, /:focus-visible \{\s*outline: 2px solid CanvasText !important;/);
  assert.match(block, /\.studio-main \{ border: 1px solid ButtonText !important; \}/);
});
