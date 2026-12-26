import assert from "node:assert/strict";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { takeValue, type Compared } from "../../src/features/record/compareRows.ts";
import type { Get, Place } from "../../src/features/record/form.ts";
import { itemForm } from "../../src/features/record/item.ts";
import {
  appliedSaid, EQUAL, holdWord, isValuesKey, isWipeKey, noteOf, planned, READ_ONLY, reviewOf, reviewStale, shareOf, shownLines, SPLIT_LEAST, SPLIT_MOST, SPLIT_START, splitAt, splitKey, splitSaid, spotDelta, spotOf,
  spotWord, stepped, valueLines, valuesSaid, type ValueLine,
} from "../../src/features/record/valuesRules.ts";

/** An item as its form reads it: every field 0 but those given, by label, in every place of the field. */
function item(type: number, values: Record<string, string | number> = {}): Compared {
  const held = new Map<string, string>([[JSON.stringify(["key"]), String(type * 256 + 1)]]);
  const at = (path: Step[]) => JSON.stringify(path);
  const write = (p: Place, text: string) => {
    if (Array.isArray(p)) return void held.set(at(p), text);
    for (let i = 0; i < p.size; i++) held.set(at([p.list, p.byte + i]), String(Math.floor(Number(text) / 256 ** i) % 256));
  };
  const get: Get = (path) => held.get(at(path));
  const groups = itemForm(get);
  for (const f of groups.flatMap((g) => g.fields)) f.at.forEach((p) => write(p, String(values[f.label] ?? 0)));
  return { groups, get, nameOf: () => undefined };
}
const line = (lines: ValueLine[], label: string) => lines.find((l) => l.label === label)!;
const key = (k: string, more: Partial<{ shiftKey: boolean; ctrlKey: boolean; altKey: boolean; metaKey: boolean; repeat: boolean; isComposing: boolean }> = {}) => ({ key: k, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, ...more });

const light = item(1, { Name: "Light", "Min attack": 24, "Required level": 70, STR: 2, Endurance: 120 });
const fury = item(1, { Name: "Fury", "Min attack": 43, "Required level": 19, STR: 6, Endurance: 120 });

test("the lines: every value of the two rows, what the current row holds and what the reference holds", () => {
  const lines = valueLines(light, fury, true);
  const attack = line(lines, "Min attack");
  assert.deepEqual([attack.now, attack.then, attack.a, attack.b, attack.differs, attack.hold], ["24", "43", 24, 43, true, null]);
  // What a tick writes is what the old window's one value writes: every place of the field.
  const taken = takeValue([light, fury], attack.id, 1);
  assert.ok("writes" in taken);
  assert.deepEqual(attack.writes, taken.writes);
  assert.ok(attack.writes.length > 0);
  // A name is no count: it has no bar.
  const name = line(lines, "Name");
  assert.deepEqual([name.now, name.then, name.a, name.b, name.hold], ["Light", "Fury", null, null, null]);
  // The same on both sides is said, and never written.
  const same = line(lines, "Endurance");
  assert.deepEqual([same.differs, same.hold, same.writes], [false, EQUAL, []]);
  assert.equal(new Set(lines.map((l) => l.id)).size, lines.length);
});

test("the refusals of the old window hold: who the row is, a column that is read only, a value its type cannot hold", () => {
  // Another kind of item: its type and ID are never given.
  const helm = item(16, { Name: "Helm", Defense: 30, "Type byte": 16 });
  const lines = valueLines(light, helm, true);
  const type = line(lines, "Type byte");
  assert.deepEqual([type.hold?.word, type.hold?.why, type.writes], ["Identity", "Type byte says which item it is", []]);
  // A value only one of them has.
  assert.deepEqual([line(lines, "Reach").then, line(lines, "Reach").hold?.word], ["–", "No value"]);
  // A column the table lets no one change.
  const locked = valueLines({ ...light, fixed: (path) => path[0] === "required_level" }, fury, true);
  assert.deepEqual(line(locked, "Required level").hold, { word: "Read only", why: "Required level cannot be changed in this table" });
  assert.equal(line(locked, "Min attack").hold, null, "the others can still be given");
  // A number the current row's own type cannot hold.
  const small = valueLines({ ...light, typeOf: () => "byte" }, item(1, { Name: "Fury", "Required level": 300 }), true);
  assert.equal(line(small, "Required level").hold?.word, "Invalid");
  assert.match(line(small, "Required level").hold!.why, /^Required level: 300 /);
  assert.deepEqual(["x says which item it is", "x cannot be changed in this table", "the first item already holds that x", "that item has no x", "there is no such value here", "x: 9 is too large"].map(holdWord),
    ["Identity", "Read only", "Equal", "No value", "No value", "Invalid"]);
});

test("a table that cannot be changed: every line is held, and nothing is ever planned", () => {
  const lines = valueLines(light, fury, false);
  assert.ok(lines.every((l) => l.hold === READ_ONLY && l.writes.length === 0));
  assert.deepEqual(planned(lines, new Set(lines.map((l) => l.id))), []);
  assert.deepEqual(noteOf({ editable: false, stale: false, dirty: false, problem: null }), { tone: "ok", text: "This table is read only: nothing is changed here." });
});

test("what is shown, what is planned, and the line at the models' foot", () => {
  const lines = valueLines(light, fury, true);
  const differ = shownLines(lines, true);
  assert.ok(differ.length < lines.length && differ.every((l) => l.differs));
  assert.equal(shownLines(lines, false).length, lines.length);
  const attack = line(lines, "Min attack"), level = line(lines, "Required level"), same = line(lines, "Endurance");
  // Only what is ticked and can be given, in the form's order whatever the order of the ticks.
  assert.deepEqual(planned(lines, new Set([attack.id, same.id, level.id])).map((l) => l.label), lines.filter((l) => [attack.id, level.id].includes(l.id)).map((l) => l.label));
  // The pointer's line, else the last ticked, else the first that can be given.
  assert.equal(spotOf(differ, level.id, attack.id)?.id, level.id);
  assert.equal(spotOf(differ, null, attack.id)?.id, attack.id);
  assert.equal(spotOf(differ, "gone", null)?.id, differ.find((l) => !l.hold && l.a !== null)!.id, "a number before a name: the foot draws bars");
  const words = differ.filter((l) => l.a === null);
  if (words.length) assert.equal(spotOf(words, null, null)?.id, words.find((l) => !l.hold)?.id ?? words[0]!.id, "words alone: the first that can be given");
  assert.equal(spotOf([same], null, null)?.id, same.id, "a list of held lines still shows its first");
  assert.equal(spotOf([], null, null), null);
  assert.deepEqual([spotWord(attack, false, false), spotWord(attack, true, false), spotWord(attack, true, true), spotWord(same, false, false)], ["Difference", "Selected", "Proposed", "Equal"]);
  assert.deepEqual([spotDelta(attack), spotDelta(level), spotDelta(same), spotDelta(line(lines, "Name"))], ["+19", "−51", null, null]);
  // The bars: each number against the larger of the two.
  assert.deepEqual([shareOf(24, attack), shareOf(43, attack), shareOf(0, attack), shareOf(1, { a: 1, b: 9000 })], [56, 100, 0, 2]);
});

test("a review goes stale when the table changes under it", () => {
  const lines = valueLines(light, fury, true);
  const given = planned(lines, new Set([line(lines, "Min attack").id, line(lines, "STR").id]));
  const seen = reviewOf(given);
  assert.deepEqual(seen.map((r) => [r.now, r.then]), [["2", "6"], ["24", "43"]].sort((x, y) => given.findIndex((g) => g.now === x[0]) - given.findIndex((g) => g.now === y[0])));
  assert.equal(reviewStale(seen, lines, given), false);
  // The reference's value is another one now.
  assert.equal(reviewStale(seen, valueLines(light, item(1, { Name: "Fury", "Min attack": 44, "Required level": 19, STR: 6, Endurance: 120 }), true), given), true);
  // The current row took the value by another way: the line is held now.
  assert.equal(reviewStale(seen, valueLines(item(1, { Name: "Light", "Min attack": 43, "Required level": 70, STR: 2, Endurance: 120 }), fury, true), given), true);
  // The table became read only.
  assert.equal(reviewStale(seen, valueLines(light, fury, false), given), true);
  assert.equal(reviewStale([{ id: "gone", now: "1", then: "2" }], lines, []), true);
  // A line ticked earlier that was held when the review was made, and can be given again since: the apply would
  // write a value the review never showed, so the review no longer holds.
  const more = planned(lines, new Set([line(lines, "Min attack").id, line(lines, "STR").id, line(lines, "Required level").id]));
  assert.equal(more.length, 3);
  assert.equal(reviewStale(seen, lines, more), true, "never a value that was not reviewed");
  assert.equal(reviewStale(reviewOf(more), lines, more), false);
  assert.deepEqual(noteOf({ editable: true, stale: true, dirty: true, problem: null }), { tone: "bad", text: "The rows changed. Go back and check the values." });
});

test("the divider of Wipe: its ends, its keys, and where a pointer puts it", () => {
  assert.deepEqual([SPLIT_LEAST, SPLIT_MOST, SPLIT_START], [4, 96, 50]);
  assert.deepEqual([splitKey("ArrowLeft", false, 50), splitKey("ArrowDown", false, 50), splitKey("ArrowRight", false, 50), splitKey("ArrowUp", false, 50)], [49, 49, 51, 51]);
  assert.deepEqual([splitKey("ArrowLeft", true, 50), splitKey("ArrowRight", true, 90), splitKey("ArrowLeft", true, 9)], [40, 96, 4]);
  assert.deepEqual([splitKey("Home", false, 50), splitKey("End", false, 50), splitKey("Enter", false, 12), splitKey("a", false, 12)], [4, 96, 50, undefined]);
  assert.deepEqual([splitAt(540, 0, 1080), splitAt(0, 0, 1080), splitAt(2000, 0, 1080), splitAt(370, 100, 1000), splitAt(5, 0, 0)], [50, 4, 96, 27, 50]);
  assert.equal(splitSaid(50), "50 percent current model");
});

test("the keys: Shift+V opens the page, W alone wipes, neither held down nor while text is composed", () => {
  assert.equal(isValuesKey(key("V", { shiftKey: true })), true);
  assert.equal(isValuesKey(key("v", { shiftKey: true })), true);
  assert.deepEqual([isValuesKey(key("v")), isValuesKey(key("V", { shiftKey: true, ctrlKey: true })), isValuesKey(key("V", { shiftKey: true, repeat: true })), isValuesKey(key("V", { shiftKey: true, isComposing: true }))], [false, false, false, false]);
  assert.equal(isWipeKey(key("w")), true);
  assert.deepEqual([isWipeKey(key("W", { shiftKey: true })), isWipeKey(key("w", { altKey: true })), isWipeKey(key("w", { repeat: true })), isWipeKey(key("x"))], [false, false, false, false]);
});

test("the reference steps round its list, and the words", () => {
  assert.deepEqual([stepped(5, 0, 1), stepped(5, 4, 1), stepped(5, 0, -1), stepped(5, -1, 1), stepped(5, -1, -1), stepped(0, 0, 1)], [1, 0, 4, 0, 4, -1]);
  assert.deepEqual([valuesSaid(1), valuesSaid(3)], ["1 value", "3 values"]);
  assert.equal(appliedSaid(1, "Long Sword", "Bastard Sword"), "1 value of Long Sword: now as Bastard Sword has it. Undo takes it back.");
  assert.equal(appliedSaid(2, "Long Sword", "Bastard Sword"), "2 values of Long Sword: now as Bastard Sword has them. Undo takes them all back.");
  assert.deepEqual(noteOf({ editable: true, stale: false, dirty: true, problem: null }).text, "The table's other unsaved edits stay as they are.");
  assert.deepEqual(noteOf({ editable: true, stale: false, dirty: false, problem: null }).text, "The file stays unchanged until you save.");
  assert.deepEqual(noteOf({ editable: true, stale: false, dirty: false, problem: "A row is gone." }), { tone: "bad", text: "A row is gone." });
});
