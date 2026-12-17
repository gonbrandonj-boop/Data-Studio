import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { isFile } from "../../src/lib/quickEdit.ts";
test("a file is matched by its whole file name and folder", () => {
  assert.ok(isFile("tables\\item.sdata", "tables\\item.sdata"));
  assert.ok(isFile("data/Monster/Monster.MON", "monster\\monster.mon"));
  assert.ok(!isFile("tables\\setitem.sdata", "item.sdata"));
  assert.ok(!isFile("Monster\\Wolf\\monster.MON", "monster\\monster.mon"));
});
test("Quick edit is in the sidebar with the pins", () => {
  assert.match(readFileSync(new URL("../../src/components/Shell.tsx", import.meta.url), "utf8"), /^ {6}<QuickEdit \/>$/m);
  assert.match(readFileSync(new URL("../../src/components/QuickEdit.tsx", import.meta.url), "utf8"), /<Pins /);
});
