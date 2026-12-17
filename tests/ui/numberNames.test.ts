// The one box for a number with a name (NumberChoice.tsx) as its pure rules drive it.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Option } from "../../src/features/record/form.ts";
import { FORMS } from "../../src/features/record/forms.ts";
import { choiceLabel, listPlace, searchChoices, sureChoice, typedChoice } from "../../src/features/record/numberNames.ts";

const EFFECTS: Option[] = [[0, "None"], [1, "Cures Sleep"], [2, "Cures Silence"], [11, "15 s"], [12, "1 Etin"], [52, "Cures all"], [3, "3"]];
const numbers = (options: readonly Option[]) => options.map(([n]) => n);

test("a number is shown with its name, one without a name alone and as typed", () => {
  assert.equal(choiceLabel(EFFECTS, "0"), "0 - None");
  for (const text of ["99", "007", "", "12x", " 1"]) assert.equal(choiceLabel(EFFECTS, text), text);
  assert.equal(choiceLabel(EFFECTS, "3"), "3", "a name that is only the number is not said twice");
});

test("part of a name or a number finds the choices, the very number first", () => {
  assert.deepEqual(numbers(searchChoices(EFFECTS, "cures si")), [2]);
  assert.deepEqual(numbers(searchChoices(EFFECTS, "2")), [2, 12, 52]);
  assert.deepEqual(numbers(searchChoices([[41, "Resurrects 1 target"], ...EFFECTS], "1 et")), [12, 41]);
  assert.equal(searchChoices(EFFECTS, "").length, EFFECTS.length);
});

test("a typed number goes to the form exactly as typed, also one with no name, and Enter never changes it to another", () => {
  assert.deepEqual([typedChoice(EFFECTS, "52")].map((t) => [t.text, t.number, t.hits[t.active]?.[0]]), [["52", true, 52]]);
  for (const text of ["230", "5", "-", "", "0_1"]) {
    const t = typedChoice(EFFECTS, text);
    assert.deepEqual([t.text, t.number, t.active], [text, true, -1], text);
  }
  const wrong = typedChoice(EFFECTS, "12x");
  assert.deepEqual([wrong.number, wrong.hits.length], [true, 0], "the form says what is wrong with it");
});

test("a name is looked for, also one that starts with a digit; its best hit is what Enter takes", () => {
  const t = typedChoice(EFFECTS, "sil");
  assert.deepEqual([t.number, t.hits[t.active]?.[0]], [false, 2]);
  const seconds = typedChoice(EFFECTS, "15 s");
  assert.deepEqual([seconds.number, seconds.hits[seconds.active]?.[0]], [false, 11]);
  assert.deepEqual([typedChoice(EFFECTS, "zzz")].map((x) => [x.number, x.active]), [[false, -1]]);
});

test("words after a number and a dash are its name, whatever they are: a label pasted, undone to or half erased", () => {
  for (const [typed, number, taken] of [["05 - None", "05", undefined], ["12 - 1 Etin", "12", 12], ["12 - 1 Eti", "12", 12], ["12 -", "12", 12], ["12x - 1 Etin", "12x", undefined], [" - None", "", undefined]] as const) {
    const t = typedChoice(EFFECTS, typed);
    assert.deepEqual([t.text, t.number, t.hits[t.active]?.[0]], [number, true, taken], typed);
  }
});

test("in every form, a choice's own name typed finds that choice, and its label is its number", () => {
  const lists = new Map<string, readonly Option[]>();
  for (const [name, form] of Object.entries(FORMS))
    for (let type = 0; type < 256; type++)
      {
        const get = (path: readonly (string | number)[]) => (path[0] === "key" ? String(type * 256) : path[0] === "type_effect" ? String(type % 8) : "0");
        for (const f of form(get).flatMap((g) => g.fields)) if (f.options) lists.set(JSON.stringify(f.options), f.options);
        if (name !== "Item" && type > 7) break;
      }
  assert.ok(lists.size > 20, String(lists.size));
  for (const options of lists.values())
    for (const [n, name] of options) {
      const label = typedChoice(options, choiceLabel(options, String(n)));
      assert.deepEqual([label.number, label.text], [true, String(n)], name);
      if (options.filter((o) => o[1].toLowerCase() === name.toLowerCase()).length > 1) continue;
      const t = typedChoice(options, name);
      assert.equal(t.number ? Number(t.text) : t.hits[t.active]?.[0], n, name);
    }
});

test("the list goes under its box, above it near the window's bottom, and stays inside the window", () => {
  const view = { width: 1600, height: 900 }, box = { left: 1400, width: 190 };
  const under = listPlace({ ...box, top: 100, bottom: 128 }, view);
  assert.deepEqual([under.top, under.bottom, under.maxHeight], [132, undefined, 288]);
  assert.ok(under.left + under.maxWidth <= 1592);
  const over = listPlace({ ...box, top: 840, bottom: 868 }, view);
  assert.deepEqual([over.top, over.bottom, over.maxHeight], [undefined, 64, 288]);
});

test("words are taken without a look at the list only when they mean one choice", () => {
  const two: Option[] = [[1, "Cures Sleep"], [2, "Cures Silence"], [3, "Fast"], [4, "A bit fast"], [5, "Twin"], [6, "Twin"]];
  assert.equal(sureChoice(two, "cures"), undefined, "two hold it");
  assert.equal(sureChoice(two, "twin"), undefined, "two have that very name");
  assert.equal(sureChoice(two, "zzz"), undefined);
  assert.deepEqual([sureChoice(two, "silence")?.[0], sureChoice(two, " FAST ")?.[0]], [2, 3]);
});
