import assert from "node:assert/strict";
import { test } from "node:test";
import { hasScript, layerWords, recipeNotes, roleNames, scriptRolesWords, showsKeyWrites } from "../../src/features/legacy/sahRecipe.ts";

const doc = (layers: unknown, roles?: { name: string }[]) => ({ format: "sah-recipe", version: 1, layers, roles }) as never;

test("a recipe's layers are named in order, and one without a list of layers names none", () => {
  assert.equal(layerWords(doc([{ kind: "cipher" }, { kind: "codec" }, 7])), "cipher → codec → ?");
  assert.equal(layerWords(doc(undefined)), "");
});

test("a script is found however deep, so its switch is shown", () => {
  assert.equal(hasScript([{ kind: "reverse" }]), false);
  assert.equal(hasScript([{ kind: "group", layers: [{ kind: "partial", layers: [{ kind: "script", source: "" }] }] }]), true);
  assert.equal(hasScript(undefined), false);
});

test("a recipe naming no roles takes one key file", () => {
  assert.deepEqual(roleNames(doc([])), ["key"]);
  assert.deepEqual(roleNames(doc([], [{ name: "left" }, { name: "right" }])), ["left", "right"]);
});

const facts = (over: object = {}) => ({ exposesKeys: false, keyWritesWarning: "", scriptRoles: [], notes: [], ...over });
const entry = (over: object = {}) => ({ doc: doc([]), enabled: true, source: "", added: "", roles: {}, ...over }) as never;

test("the key-writes switch shows only for a recipe the engine says exposes its keys", () => {
  assert.equal(showsKeyWrites(entry({ facts: facts({ exposesKeys: true, keyWritesWarning: "weak" }) })), true);
  assert.equal(showsKeyWrites(entry({ facts: facts() })), false);
  assert.equal(showsKeyWrites(entry()), false);
  assert.equal(showsKeyWrites(entry({ unread: {}, facts: facts({ exposesKeys: true }) })), false);
});

test("the scripts switch names the key roles its scripts see, or no keys", () => {
  assert.equal(scriptRolesWords(facts({ scriptRoles: [["2", ["key"]], ["1.3", ["left", "right"]]] })), "key (layer 2); left, right (layer 1.3)");
  assert.equal(scriptRolesWords(facts({ scriptRoles: [["2", []]] })), "no keys");
  assert.equal(scriptRolesWords(undefined), "no keys");
});

test("a recipe's notes are shown as the engine gave them, none for one that did not read", () => {
  const notes = ["Warning: weak", "This format's key id makes passwords quicker to guess"];
  assert.deepEqual(recipeNotes(entry({ facts: facts({ notes }) })), notes);
  assert.deepEqual(recipeNotes(entry()), []);
  assert.deepEqual(recipeNotes(entry({ unread: {}, facts: facts({ notes }) })), []);
});
