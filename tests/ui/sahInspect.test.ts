import assert from "node:assert/strict";
import { test } from "node:test";
import { applyPatch, hexGroups, withRecent } from "../../src/features/legacy/sahInspect.ts";

const recipe = JSON.stringify({ format: "sah-recipe", version: 1, layers: [{ kind: "cipher", recipe: { header: 16 } }, { kind: "reverse" }] });

test("a hint's patch changes the recipe's text as the engine's patch says", () => {
  const replaced = JSON.parse(applyPatch(recipe, [{ op: "replace", path: "/layers/0/recipe/header", value: 19 }]));
  assert.equal(replaced.layers[0].recipe.header, 19);
  const added = JSON.parse(applyPatch(recipe, [{ op: "add", path: "/layers/1", value: { kind: "codec", codec: { codec: "zlib" } } }]));
  assert.deepEqual(added.layers.map((l: { kind: string }) => l.kind), ["cipher", "codec", "reverse"]);
  const removed = JSON.parse(applyPatch(recipe, [{ op: "remove", path: "/layers/1" }, { op: "add", path: "/name", value: "x" }]));
  assert.equal(removed.layers.length, 1);
  assert.equal(removed.name, "x");
});

test("a patch whose path leads nowhere, or text that is not JSON, is refused", () => {
  assert.throws(() => applyPatch(recipe, [{ op: "replace", path: "/layers/5", value: 1 }]), /leads nowhere/);
  assert.throws(() => applyPatch(recipe, [{ op: "remove", path: "/nope" }]), /leads nowhere/);
  assert.throws(() => applyPatch(recipe, [{ op: "add", path: "/no/deeper", value: 1 }]), /leads nowhere/);
  assert.throws(() => applyPatch("{", [{ op: "remove", path: "/a" }]));
});

test("profile files used lately: the newest first, once each, bad entries dropped", () => {
  assert.deepEqual(withRecent(null, "C:/a.json"), ["C:/a.json"]);
  assert.deepEqual(withRecent(JSON.stringify(["C:/a.json", "C:/b.json"]), "C:/b.json"), ["C:/b.json", "C:/a.json"]);
  assert.deepEqual(withRecent(JSON.stringify(["C:/a.json", 7]), null), ["C:/a.json"]);
  assert.deepEqual(withRecent("not json", null), []);
  assert.equal(withRecent(JSON.stringify(Array.from({ length: 30 }, (_, i) => `C:/${i}.json`)), "C:/new.json").length, 12);
});

test("a head is grouped by 4 bytes", () => {
  assert.equal(hexGroups("5341480000000000"), "53414800 00000000");
  assert.equal(hexGroups(""), "");
});
