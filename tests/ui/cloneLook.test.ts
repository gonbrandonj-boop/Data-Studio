import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { boxWords, followOffer, isCostume, listsKey, lookMade, lookWanted, noLook, offerLine, openLists, shutList, skinOf, withEnding, type Look, type LookOffer } from "../../src/components/cloneLookRules.ts";

const OFFER: LookOffer = { archiveId: 1, lists: [{ entry: 40, list: "Item\\01.ITM" }], record: 3, naming: "name", mesh: "sword.3DO", texture: "sword.dds", meshes: 1, textures: 1, meshNew: "sword_2.3DO", textureNew: "sword_2.dds", notes: [] };
/** An upper armour worn by two bodies: a mesh each, and one texture. */
const ARMOUR: LookOffer = { archiveId: 1, lists: [{ entry: 14, list: "Character\\Human\\humf_upper.MLT" }, { entry: 22, list: "Character\\Elf\\elmr_upper.MLT" }], record: 5, naming: "ending", mesh: "plate.3DC", texture: "plate.dds", meshes: 2, textures: 1, meshNew: "2", textureNew: "2", notes: ["huwf_upper.MLT is not in this client: that body draws nothing of the item, and nothing of the copy."] };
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
  assert.equal(skinOf(texture, [], SEEN), null, "no list is no look");
  assert.equal(skinOf(texture, [7], null), null, "the client's index is not known");
  assert.deepEqual(skinOf(texture, [7], SEEN), { tables: [7], seen: SEEN, texture: "blue.dds", mesh: null, expect: undefined });
  const both: Look = { ...texture, mesh: true };
  // The copy itself names the entry its preview showed.
  assert.deepEqual(skinOf(both, [7], SEEN, 12), { tables: [7], seen: SEEN, texture: "blue.dds", mesh: "sword_2.3DO", expect: 12 });
});

test("an armour's look is asked with one ending, over the list of every body that wears it", () => {
  assert.equal(offerLine(ARMOUR), "The original is model 5 of 2 lists, one per body that wears it (humf_upper.MLT, elmr_upper.MLT): 2 model files and 1 texture file.");
  assert.match(offerLine({ ...ARMOUR, textures: 0, texture: null }), /2 model files and no texture\.$/);
  // The boxes hold an ending, and say what it does to a name; a weapon's hold the file's name.
  const mesh = boxWords(ARMOUR, "mesh");
  assert.deepEqual([mesh.label, mesh.typed], ["Its own model files", "The ending of the names of the copy's own model files"]);
  assert.equal(mesh.hint, "Each of the 2 files is copied under its own name with this ending: plate.3DC with 2 becomes plate_2.3DC");
  assert.equal(boxWords(ARMOUR, "texture").label, "Its own texture file", "one texture: one file");
  assert.deepEqual(boxWords(OFFER, "texture"), { label: "Its own texture file", typed: "The name of the copy's own texture file", hint: "A copy of sword.dds" });
  assert.equal(withEnding("plate.dds", "b"), "plate_b.dds");
  assert.equal(withEnding("plate", "b"), "plate_b");
  // The form starts with the ending the client found free, and sends every list's table.
  const look: Look = { ...noLook(ARMOUR), mesh: true };
  assert.deepEqual(skinOf(look, [7, 9], SEEN, 6), { tables: [7, 9], seen: SEEN, texture: null, mesh: "2", expect: 6 });
  // The tables are opened again only when the lists are others.
  assert.equal(listsKey(ARMOUR), "14,22");
  assert.equal(listsKey({ ...ARMOUR, record: 6 }), listsKey(ARMOUR));
  assert.deepEqual([listsKey(null), listsKey({ why: "no" })], ["", ""]);
  const made = lookMade(look, { lists: ARMOUR.lists.map((l) => l.list), entry: 6, files: 2, lines: [] });
  // One texture shared by both bodies is one file, whatever the number of lists.
  const shared = lookMade({ ...noLook(ARMOUR), texture: true }, { lists: ARMOUR.lists.map((l) => l.list), entry: 6, files: 1, lines: [] });
  assert.match(shared, /its own texture file: model 6 was added to 2 lists/);
  assert.match(shared, /the new file waits in its change list/);
  // Worn by one body: one list, and one file of a kind is named as one.
  const lone: LookOffer = { ...ARMOUR, lists: ARMOUR.lists.slice(0, 1), meshes: 1 };
  assert.equal(offerLine(lone), "The original is model 5 of humf_upper.MLT, the list of the one body that wears it: 1 model file and 1 texture file.");
  assert.deepEqual([boxWords(lone, "mesh").label, boxWords(lone, "mesh").typed], ["Its own model file", "The ending of the name of the copy's own model file"]);
  assert.match(boxWords(lone, "mesh").hint, /^The file is copied under its own name with this ending/);
  assert.match(made, /its own model files: model 6 was added to 2 lists \(humf_upper\.MLT, elmr_upper\.MLT\), which are not saved yet/);
  assert.match(made, /Save this table and those lists, then the client: the new files wait in its change list/);
  const form = readFileSync("src/components/QuickClone.tsx", "utf8");
  assert.ok(form.includes("useEffect(() => setLookTables(null), [listEntries]);"), "other lists: the tables open are not sent for them");
  assert.ok(form.includes('const wanted = lookWanted(look) && !(offer && "why" in offer);'), "a row that lost its model's list is not left waiting for one");
  assert.ok(readFileSync("src/components/CloneLook.tsx", "utf8").includes('look.texture && !look.mesh ? "texture" : "mesh"'), "the hint is of the files ticked");
  assert.ok(form.includes("own?.tables.forEach((t) => void track(t, all)"), "every list's table is busy while the copy is made");
});

test("the message says which files the copy got, and that the list and the client are still to be saved", () => {
  const plan = { lists: ["Item\\01.ITM"], entry: 12, files: 1, lines: [] };
  const one = lookMade({ ...noLook(OFFER), texture: true }, plan);
  assert.match(one, /its own texture file: model 12 was added to 01\.ITM, which is not saved yet/);
  assert.match(one, /Save this table and 01\.ITM, then the client: the new file waits in its change list/);
  const both = lookMade({ ...noLook(OFFER), texture: true, mesh: true }, { ...plan, files: 2 });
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

test("every list is opened, and a table opened for the form is kept for its close even when another list fails", async () => {
  type Opened = { added: boolean; info: { tableId: number; title: string; editable: boolean; readOnlyReason?: string | null } };
  const table = (tableId: number, added: boolean, editable = true): Opened => ({ added, info: { tableId, title: `Character\\Human\\l${tableId}.MLT`, editable, readOnlyReason: editable ? null : "the client is read only" } });
  const kept: number[] = [];
  const keep = (ids: number[]) => void kept.push(...ids);
  // All open: in the order asked, and only the ones this form opened are kept for closing.
  const all = await openLists([14, 22, 30], (entry) => Promise.resolve(table(entry, entry !== 22)), keep);
  assert.deepEqual(all.map((o) => o.info.tableId), [14, 22, 30]);
  assert.deepEqual(kept, [14, 30]);
  assert.equal(shutList(all), null);
  // One fails at once and another opens only later: both the early and the late table are kept.
  kept.length = 0;
  let late: (o: Opened) => void = () => undefined;
  const slow = new Promise<Opened>((done) => (late = done));
  const failing = openLists([1, 2, 3], (entry) => (entry === 1 ? Promise.resolve(table(1, true)) : entry === 2 ? Promise.reject(new Error("2 cannot be read")) : slow), keep);
  await assert.rejects(failing, /2 cannot be read/);
  assert.deepEqual(kept, [1]);
  late(table(3, true));
  await slow;
  await Promise.resolve();
  assert.deepEqual(kept, [1, 3], "the one that came after the failure is closed with the form too");
  // A list that takes no row: said by its file name with the reason, and no table is sent.
  assert.equal(shutList([table(14, true), table(22, true, false)]), "l22.MLT is read only: the client is read only, so it takes no model for the copy.");
  assert.equal(shutList([{ info: { title: "Item\\01.ITM", editable: false } }]), "01.ITM is read only, so it takes no model for the copy.");
});

/** A costume worn by eight bodies: a record of the costume table, drawn from 32 lists, none opened as a table. */
const COSTUME: LookOffer = { archiveId: 1, lists: [], record: 12, naming: "ending", mesh: "robe.3DC", texture: "robe.dds", meshes: 30, textures: 9, meshNew: "2", textureNew: "2", notes: [], costume: { table: "Item\\DualLayerClothes.SData", lists: 32, left: 7 } };

test("a costume's look waits for no table: its lists are changed in the client's change list", () => {
  assert.equal(isCostume(COSTUME), true);
  assert.equal(isCostume(ARMOUR), false);
  assert.equal(isCostume({ why: "no model" }), false);
  assert.equal(isCostume(null), false);
  assert.equal(listsKey(COSTUME), "", "no list is opened for it");
  const look: Look = { ...noLook(COSTUME), mesh: true };
  // Any other look with no table open is still not asked for.
  assert.equal(skinOf(look, null, SEEN), null);
  assert.deepEqual(skinOf(look, null, SEEN, undefined, true), { tables: [], seen: SEEN, texture: null, mesh: "2", expect: undefined });
  assert.deepEqual(skinOf({ ...look, texture: true }, null, SEEN, 59, true), { tables: [], seen: SEEN, texture: "2", mesh: "2", expect: 59 });
  assert.equal(skinOf(look, null, null, undefined, true), null, "the client's index is not known");
  assert.equal(skinOf(noLook(COSTUME), null, SEEN, undefined, true), null, "nothing ticked asks for no look");
});

test("a costume's words name its table, how many lists draw it and how many numbers are left", () => {
  assert.equal(
    offerLine(COSTUME),
    "The original is costume 12 of DualLayerClothes.SData, drawn from 32 lists of the bodies that wear it: 30 model files and 9 texture files. A copy with its own files takes one of the 7 costume numbers still free.",
  );
  assert.match(offerLine({ ...COSTUME, costume: { ...COSTUME.costume!, lists: 1, left: 1 } }), /drawn from 1 list of .* takes the last free costume number\.$/);
  // The boxes hold one ending for every file, as an armour's.
  assert.equal(boxWords(COSTUME, "mesh").hint, "Each of the 30 files is copied under its own name with this ending: robe.3DC with 2 becomes robe_2.3DC");
  const made = lookMade({ ...noLook(COSTUME), texture: true, mesh: true }, { lists: [], entry: 59, files: 39, lines: [], costume: { table: "Item\\DualLayerClothes.SData", lists: 32, left: 6 } });
  assert.equal(made, " It has its own texture and model files: costume 59 was added to DualLayerClothes.SData and its rows to 32 lists, in the client's change list with the new files. Save this table, then the client.");
});

test("what a refused copy said stays until the form is changed, though the files are read again", () => {
  const form = readFileSync("src/components/QuickClone.tsx", "utf8");
  // The preview is read again after a refusal: that read must not take the refusal's words away.
  const preview = form.slice(form.indexOf("setPreview(null);"), form.indexOf("api.tableClonePreview("));
  assert.ok(preview.length > 0 && !preview.includes("setError(null)"), "the preview's read does not clear what Create said");
  assert.ok(form.includes("const edited = JSON.stringify([typed, extras, overRow ?? null, [...chosen].sort(), look, ownIcon]);"), "what was typed and ticked, by value");
  assert.ok(form.includes("}, [edited, can]);"), "only a change of that clears it");
  // A costume's numbers and a free ending are the change list's too, so the offer follows the client's files.
  assert.ok(form.includes("view.tableRevision, listSha, again]);"), "the look's offer is read again with the client's files and after a refused copy");
  assert.ok(form.includes("preview.skin?.entry, costume) : null;"), "a costume's copy is asked for with no table");
});
