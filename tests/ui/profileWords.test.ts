// The words of the profile registry's dialog: what a client's Properties says of its profile, and of the check.
import assert from "node:assert/strict";
import { test } from "node:test";
import { checkText, exportName, listed, profileLine, profileShort, type ClientProfile, type Profile, type ProfileTable } from "../../src/lib/legacy/profileWords.ts";

const table = (name: string, ids: string[], pinned = false): ProfileTable => ({
  table: name,
  pinned,
  forms: ids.map((id) => ({ id, label: `form ${id}`, sealed: true, note: null })),
});
const profile = (id: string, over: Partial<Profile> = {}): Profile => ({
  id,
  name: `Episode ${id.slice(2)}`,
  builtin: true,
  inherits: null,
  base: id,
  episode: 6,
  indexVersion: 0,
  tables: [table("Item.SData", ["ep6-132", "ep6"]), table("Skill.SData", ["ep6"])],
  notes: "",
  evidence: "",
  ...over,
});
const client = (over: Partial<ClientProfile> = {}): ClientProfile => ({ chosen: null, profile: null, missing: null, fromProject: false, checked: 0, other: [], unread: [], ...over });
const other = { path: "Data\\Item\\Item.SData", form: "81 bytes", expected: ["134 bytes"], pinned: false };

test("a client's Properties says its profile in a few words, and warns only when a table is off", () => {
  assert.deepEqual(profileShort(null), { text: "Reading…", warn: false });
  assert.deepEqual(profileShort(client()), { text: "None given", warn: false });
  const ep6 = profile("ep6");
  assert.deepEqual(profileShort(client({ chosen: "ep6", profile: ep6, checked: 3 })), { text: "Episode 6", warn: false });
  assert.deepEqual(profileShort(client({ chosen: "ep6", profile: ep6, checked: 3, other: [other] })), { text: "Episode 6: 1 table differs", warn: true });
  assert.deepEqual(profileShort(client({ chosen: "ep6", profile: ep6, unread: ["a", "b"] })), { text: "Episode 6: 2 tables not read", warn: true });
  assert.deepEqual(profileShort(client({ missing: "The file does not read" })), { text: "Not read", warn: true });
  // A profile that was taken out of the registry: the name the client was given is still said.
  assert.deepEqual(profileShort(client({ chosen: "gone", missing: "No profile" })), { text: "gone: not there", warn: true });
});

test("the check is one sentence that never says more than was checked", () => {
  const ep6 = profile("ep6");
  assert.match(checkText(client()), /No profile is given/);
  assert.equal(checkText(client({ chosen: "x", missing: "No profile \"x\" is in the registry any more." })), "No profile \"x\" is in the registry any more.");
  assert.equal(checkText(client({ chosen: "ep6", profile: ep6 })), "Episode 6 says nothing of a table this client has.");
  assert.equal(checkText(client({ chosen: "ep6", profile: ep6, checked: 1 })), "The one table checked is in the form Episode 6 expects.");
  assert.equal(checkText(client({ chosen: "ep6", profile: ep6, checked: 3 })), "All 3 tables checked are in the form Episode 6 expects.");
  assert.equal(checkText(client({ chosen: "ep6", profile: ep6, unread: ["x: gone"] })), "No table was checked. 1 table could not be read.");
  assert.equal(checkText(client({ chosen: "ep6", profile: ep6, checked: 4, other: [other] })), "1 table of 4 checked is in another form than Episode 6 expects.");
  assert.equal(
    checkText(client({ chosen: "ep6", profile: ep6, checked: 4, other: [other, { ...other, path: "b" }], unread: ["x: gone"] })),
    "2 tables of 4 checked are in another form than Episode 6 expects. 1 table could not be read.",
  );
});

test("a custom profile says what it stands on and how many tables it names itself", () => {
  const ep5 = profile("ep5");
  const mine = profile("mine", { name: "My server", builtin: false, inherits: "ep5", base: "ep5", tables: [table("Item.SData", ["ep6"], true), table("Skill.SData", ["ep5"])] });
  const child = profile("child", { name: "Child", builtin: false, inherits: "mine", base: "ep5", tables: [] });
  const all = [ep5, mine, child];
  assert.equal(profileLine(ep5, all), "Built in · 2 tables");
  assert.equal(profileLine(mine, all), "On Episode 5 · names 1 table itself");
  assert.equal(profileLine(child, all), "On My server · names 0 tables itself");
  assert.equal(exportName(mine, false), "mine.json");
  assert.equal(exportName(mine, true), "mine.toml");
});

test("the built-in profiles are listed first in their own order, then the custom ones by name", () => {
  const all = [profile("ep4"), profile("ep8"), profile("zz", { name: "Zeta", builtin: false }), profile("aa", { name: "alpha", builtin: false })];
  assert.deepEqual(listed(all).map((p) => p.id), ["ep4", "ep8", "aa", "zz"]);
  assert.equal(all[2].id, "zz", "the list it was given is not reordered");
});
