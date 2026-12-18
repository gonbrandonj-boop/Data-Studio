import assert from "node:assert/strict";
import { test } from "node:test";
import { NAV } from "../../src/components/nav.ts";
test("the sidebar has Home first, then the studio's own entries; the public studio has no project settings", () => {
  assert.deepEqual(NAV.map((g) => [g.title, g.items.map((i) => i.id)]), [[null, ["home"]], ["Studio", ["keys"]]]);
  assert.deepEqual(NAV.flatMap((g) => g.items).filter((i) => i.needsProject).map((i) => i.id), []);
});
