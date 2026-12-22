import assert from "node:assert/strict";
import { test } from "node:test";
import { followOffer, lookMade, lookWanted, noLook, offerLine, skinOf, type Look, type LookOffer } from "../../src/components/cloneLookRules.ts";

const OFFER: LookOffer = { archiveId: 1, entry: 40, list: "Item\\01.ITM", record: 3, mesh: "sword.3DO", texture: "sword.dds", meshNew: "sword_2.3DO", textureNew: "sword_2.dds" };
const SEEN = "ab".repeat(32);

test("the form starts with nothing ticked and the names the table found free", () => {
  const look = noLook(OFFER);
  assert.deepEqual(look, { texture: false, mesh: false, textureName: "sword_2.dds", meshName: "sword_2.3DO" });
  assert.equal(lookWanted(look), false);
  assert.equal(skinOf(look, 7, SEEN), null, "nothing ticked asks for no look");
  // A model with no texture offers no texture name.
  assert.equal(noLook({ ...OFFER, texture: null, textureNew: null }).textureName, "");
  assert.equal(offerLine({ ...OFFER, texture: null }), "The original is model 3 of 01.ITM: sword.3DO with no texture.");
  assert.equal(offerLine(OFFER), "The original is model 3 of 01.ITM: sword.3DO with sword.dds.");
});

test("only a ticked file is sent by name, and nothing is sent before the list's table is open", () => {
  const texture: Look = { ...noLook(OFFER), texture: true, textureName: "blue.dds" };
  assert.equal(skinOf(texture, null, SEEN), null, "the list is not open yet");
  assert.equal(skinOf(texture, 7, null), null, "the client's index is not known");
  assert.deepEqual(skinOf(texture, 7, SEEN), { tableId: 7, seen: SEEN, texture: "blue.dds", mesh: null, expect: undefined });
  const both: Look = { ...texture, mesh: true };
  // The copy itself names the entry its preview showed.
  assert.deepEqual(skinOf(both, 7, SEEN, 12), { tableId: 7, seen: SEEN, texture: "blue.dds", mesh: "sword_2.3DO", expect: 12 });
});

test("the message says which files the copy got, and that the list and the client are still to be saved", () => {
  const plan = { list: "Item\\01.ITM", entry: 12, lines: [] };
  const one = lookMade({ ...noLook(OFFER), texture: true }, plan);
  assert.match(one, /its own texture file: model 12 was added to 01\.ITM, which is not saved yet/);
  assert.match(one, /Save this table and 01\.ITM, then the client: the new file waits in its change list/);
  const both = lookMade({ ...noLook(OFFER), texture: true, mesh: true }, plan);
  assert.match(both, /its own texture and model files: model 12/);
  assert.match(both, /the new files wait in its change list/);
  assert.match(lookMade({ ...noLook(OFFER), mesh: true }, plan), /its own model file: model 12/);
});

test("an offer read again keeps the ticks and a typed name, and renews a name nobody typed", () => {
  const first = followOffer(noLook(null), OFFER, null);
  assert.deepEqual(first, noLook(OFFER), "the first offer fills the names");
  const later: LookOffer = { ...OFFER, record: 9, mesh: "axe.3DO", texture: "axe.dds", meshNew: "axe_2.3DO", textureNew: "axe_2.dds" };
  const typed: Look = { texture: true, mesh: false, textureName: "blue.dds", meshName: "sword_2.3DO" };
  assert.deepEqual(followOffer(typed, later, OFFER), { texture: true, mesh: false, textureName: "blue.dds", meshName: "axe_2.3DO" });
  // The new model has no texture: its box cannot stay ticked.
  const bare = followOffer({ ...typed, mesh: true }, { ...later, texture: null, textureNew: null }, OFFER);
  assert.deepEqual([bare.texture, bare.mesh], [false, true]);
});
