import { test } from "node:test";
import assert from "node:assert/strict";
import { enterPicks, refEnterPicks, refWords } from "../../src/features/table/pickKeys.ts";

test("Enter in the search box or the grid picks the highlighted visible choice", () => {
  assert.equal(enterPicks("input", "", [], 3, 10), 3);
  assert.equal(enterPicks("input", "ax", [1, 4], 4, 10), 4);
  assert.equal(enterPicks("grid", "12", [2], 2, 10), 2);
});

test("Enter with a search that matches nothing picks nothing", () => {
  assert.equal(enterPicks("input", "zzz", [], 3, 10), null);
});

test("Enter with a highlight outside the matches picks nothing", () => {
  assert.equal(enterPicks("input", "ax", [1, 4], 7, 10), null);
});

test("Enter on a button or elsewhere never picks", () => {
  assert.equal(enterPicks("other", "", [], 3, 10), null);
  assert.equal(enterPicks("other", "ax", [3], 3, 10), null);
});

test("Enter with no choice at the highlight picks nothing", () => {
  assert.equal(enterPicks("input", "", [], 0, 0), null);
  assert.equal(enterPicks("input", "", [], 12, 10), null);
});

test("reference picker: Enter with hits for older text picks nothing", () => {
  assert.equal(refEnterPicks("input", "swo", "sw", 0, 5), null);
  assert.equal(refEnterPicks("input", "swo", null, 0, 0), null);
});

test("reference picker: Enter with hits for the current text picks the highlighted one", () => {
  assert.equal(refEnterPicks("input", "sword", "sword", 2, 5), 2);
  assert.equal(refEnterPicks("grid", "sword", "sword", 0, 5), 0);
  assert.equal(refEnterPicks("other", "sword", "sword", 0, 5), null);
  assert.equal(refEnterPicks("input", "sword", "sword", 0, 0), null);
});

test("reference picker: its words say an before a vowel sound", () => {
  assert.deepEqual(refWords("item"), { pick: "Pick an item", placeholder: "An item name", empty: "Type part of an item name" });
  assert.deepEqual(refWords("monster"), { pick: "Pick a monster", placeholder: "A monster name", empty: "Type part of a monster name" });
  assert.equal(refWords("NPC skill").empty, "Type part of an NPC skill name");
  assert.equal(refWords("action").placeholder, "An action name");
});

test("reference picker: the enchant material search says what it finds", () => {
  assert.deepEqual(refWords("enchant material"), { pick: "Pick an enchant material", placeholder: "An enchant material name", empty: "Type part of an enchant material name" });
});
