// A file's Properties (Direction D v31's quick look): Details, Links and Bytes. Links are the lists the "What names
// this file" window shows (uses/FileUses.tsx), read when the tab is first shown.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileAskOf } from "../../src/features/uses/ask.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a file asked about is a map by its ending, in any case", () => {
  assert.deepEqual(fileAskOf(3, 7, "World\\1.WLD"), { archiveId: 3, entry: 7, name: "World\\1.WLD", map: true });
  assert.equal(fileAskOf(3, 8, "world\\1.svmap").map, true);
  assert.equal(fileAskOf(3, 9, "Item\\3DO\\01011.3DO").map, false);
});

test("Links stands between Details and Bytes for a client's file, with its count once read; the window and the tab draw the same lists", () => {
  const inspector = read("src/features/Inspector.tsx");
  assert.match(inspector, /const views: View\[\] = client \? \["details", "links", "bytes"\] : \["details", "bytes"\];/, "an archive that is no client has no tables to name its files");
  assert.match(inspector, /const shown: View = views\.includes\(view\) \? view : "details";/);
  assert.match(inspector, /const rows = found && found\.of === of \? found\.rows : null;/, "the count of the file before is never shown for this one");
  assert.match(inspector, /const FileUses = lazy\(\(\) => import\("\.\/uses\/FileUses"\)/, "the lists are loaded when Links is first shown");
  assert.match(inspector, /<FileUses asked=\{asked\} again=\{again\} close=\{\(\) => undefined\} onFound=/);
  assert.match(inspector, /tone="tinted"[\s\S]{0,260}Open in \{ASSET_LABEL\[assetType\]\}/, "the window's one lit button is Review all");
  const layer = read("src/features/uses/FileUsesLayer.tsx");
  assert.match(layer, /<FileUses asked=\{asked\} again=\{again\} close=\{close\} className="min-h-\[260px\]" \/>/);
  const lists = read("src/features/uses/FileUses.tsx");
  assert.match(lists, /if \(!leaveForms\(\)\) return;\s*close\(\);/, "a form that holds typed text is asked before a row is opened");
  assert.match(lists, /useEffect\(\(\) => onFound\?\.\(found\), \[found\]\);/);
  assert.doesNotMatch(lists, /invoke\(|api\.table(Set|Write|Save)/, "it reads only");
});
