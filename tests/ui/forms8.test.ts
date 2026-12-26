import assert from "node:assert/strict";
import test from "node:test";
import type { Get, Option } from "../../src/features/record/form.ts";
import { formOf, subtitleOf } from "../../src/features/record/forms.ts";
import { forms8, sigilEffectWords } from "../../src/features/record/forms8.ts";
import { itemCategory, WEAPONS } from "../../src/features/record/item.ts";

const ABILITIES: Option[] = [[1, "Max HP"], [4, "STR"]];
const row = (values: Record<string, string | number>): Get => (path) => (path.length === 1 && path[0]! in values ? String(values[path[0] as string]) : undefined);
const FORMS = forms8(ABILITIES, WEAPONS);
const labels = (type: string, values: Record<string, string | number>) => FORMS[type]!(row(values)).map((g) => `${g.name}: ${g.fields.map((f) => f.label).join(", ")}`);
const keys = (type: string, values: Record<string, string | number>) => FORMS[type]!(row(values)).flatMap((g) => g.fields.map((f) => String((f.at[0] as string[])[0]))).sort();

test("every column of the five rows has a place in its form, whatever the kind", () => {
  const effect = ["id", "owner", "ownerid", "count", "cond", "condvalue", "condvalue2", "kind", "p1", "p2", "p3", "p4", "p5"].sort();
  for (const kind of [0, 1, 2, 3, 4, 5, 6, 7]) assert.deepEqual(keys("SigilEffect", { kind }), effect, `kind ${kind}`);
  assert.deepEqual(keys("Sigil", {}), ["family", "familyname", "host", "sigil", "unique"]);
  assert.deepEqual(keys("WeaponSkin", {}), ["skin", "type", "weapon", "weapon1"]);
  assert.deepEqual(keys("TransformWeaponModel", {}), ["type", "weapon", "weapon1"]);
  assert.deepEqual(keys("PriestTalk", {}), ["fury_text", "light_text", "section", "value"]);
});

test("a sigil effect names the values its kind reads and keeps the others under their numbers", () => {
  assert.deepEqual(labels("SigilEffect", { owner: 1, cond: 0, kind: 1 }).slice(2), ["What it gives: Kind, Stat, Value", "Not read for this kind: Value 3, Value 4, Value 5"]);
  assert.deepEqual(labels("SigilEffect", { owner: 1, cond: 0, kind: 3 }).slice(2), ["What it gives: Kind, Trigger, Skill, Skill level, Chance, Cooldown"]);
  assert.deepEqual(labels("SigilEffect", { owner: 1, cond: 0, kind: 6 }).slice(2), ["What it gives: Kind, Hits, Percent, Lasts", "Not read for this kind: Value 4, Value 5"]);
  // A kind the game does not have: every value by its number.
  assert.deepEqual(labels("SigilEffect", { kind: 9 }).slice(2), ["What it gives: Kind", "Not read for this kind: Value 1, Value 2, Value 3, Value 4, Value 5"]);
  // Whose it is and when name their own number.
  assert.match(labels("SigilEffect", { owner: 2, cond: 2, kind: 1 })[0]!, /Owner, Family, Sigils worn$/);
  assert.match(labels("SigilEffect", { owner: 1, cond: 2, kind: 1 })[0]!, /Owner, Sigil, Sigils worn$/);
  assert.match(labels("SigilEffect", { owner: 1, cond: 2, kind: 1 })[1]!, /Seconds after the kill/);
  assert.match(labels("SigilEffect", { owner: 1, cond: 1, kind: 1 })[1]!, /HP percent/);
});

test("a sigil effect in one line", () => {
  assert.equal(sigilEffectWords(row({ owner: 1, ownerid: 12, cond: 0, kind: 1, p1: 1, p2: 500 }), ABILITIES), "Sigil 12; always; Max HP +500");
  assert.equal(sigilEffectWords(row({ owner: 2, ownerid: 3, count: 4, cond: 1, condvalue: 30, kind: 2, p1: 4, p2: 5 }), ABILITIES), "Family 3, with 4 worn; by the wearer's HP (30%); Lifesteal 5");
  assert.equal(sigilEffectWords(row({ owner: 1, ownerid: 7, cond: 2, condvalue: 10, kind: 3, p1: 3, p2: 900, p3: 100, p4: 250, p5: 3000 }), ABILITIES), "Sigil 7; for 10 s after a kill; casts skill 900 level 100 on a kill, 2.5% chance, 3000 ms apart");
  assert.equal(sigilEffectWords(row({ owner: 1, ownerid: 7, cond: 0, kind: 6, p1: 5, p2: 20, p3: 8 }), ABILITIES), "Sigil 7; always; 20% after 5 hits, for 8 s");
  // What has no name stays a number.
  assert.equal(sigilEffectWords(row({ owner: 1, ownerid: 7, cond: 4, kind: 1, p1: 99, p2: -3 }), ABILITIES), "Sigil 7; when 4; 99 -3");
  assert.equal(sigilEffectWords(row({ owner: 1, ownerid: 7, cond: 0, kind: 8 }), ABILITIES), "Sigil 7; always; kind 8");
});

test("a weapon skin's type is named as the weapon of that item type, the shields apart", () => {
  for (let type = 1; type <= 15; type++) assert.equal(itemCategory(type), type); // a type's place in WEAPONS is its number
  const on = FORMS.WeaponSkin!(row({}))[0]!.fields[1]!.options!;
  assert.deepEqual([on[0], on[14], on[15], on[16]], [[1, "One-handed sword"], [15, "Claw"], [19, "Shield"], [34, "Shield"]]);
  assert.deepEqual(FORMS.TransformWeaponModel!(row({}))[0]!.fields[0]!.options!.map((o) => o[0]), [...Array.from({ length: 15 }, (_, i) => i + 1), 19, 34]);
});

test("the record editor has these forms, and a sigil effect's line under its name", () => {
  for (const type of Object.keys(FORMS)) assert.ok(formOf(type, row({})).length > 0, type);
  assert.match(subtitleOf("SigilEffect", row({ owner: 1, ownerid: 12, cond: 0, kind: 1, p1: 1, p2: 500 })), /^Sigil 12; always; Max HP \+500$/);
});
