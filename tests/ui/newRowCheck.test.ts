// "Create new" looked at before it is made: the words of what was found, and the random box kind.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { mock } from "node:test";
import type { NewRowCheck, NewRowKind, NewRowSample } from "../../src/lib/api.ts";
import { BOX_CONTENTS, BOX_SPECIAL, boxEdits, boxHint, checkWords, columnWords, contentsWhy, lookLater, samplesWith, type Looked } from "../../src/features/table/newRowCheck.ts";
import { boxKind, itemKinds, kindCount, kindsShown, typeChoices } from "../../src/features/table/newRowWords.ts";
import { NO_OWN } from "../../src/features/table/ownShown.ts";

const check = (over: Partial<NewRowCheck> = {}): NewRowCheck => ({ id: 260, at: 3, sameName: [], namedSo: 0, found: [], more: 0, looked: ["the table's rules", "the ids it names in other tables", "the files its model draws"], notLooked: [], ...over });

test("nothing found says what was looked at, and no more than that", () => {
  const words = checkWords(check());
  assert.equal(words.clean, true);
  assert.equal(words.summary, "Looked at the table's rules, the ids it names in other tables and the files its model draws: nothing found.");
  assert.deepEqual([words.found, words.named, words.notLooked], [[], null, []]);
  const less = checkWords(check({ looked: ["the table's rules"], notLooked: ["Its model's files: this table was not opened from a client, so there is none to look in."] }));
  assert.equal(less.summary, "Looked at the table's rules: nothing found.");
  assert.equal(less.notLooked.length, 1, "what was not looked at is said beside it");
});

test("what is found is told by its column, never refuses the row, and the rest is counted", () => {
  const words = checkWords(check({
    found: [
      { kind: "file", severity: "warning", field: "model", text: "Item\\3DO\\axe.3DO is not in this client" },
      { kind: "link", severity: "warning", field: "required_level", text: "no row has 9" },
      { kind: "rule", severity: "error", field: null, text: "two rows have key 260" },
    ],
    more: 4,
  }));
  assert.equal(words.clean, false);
  assert.equal(words.summary, "7 things to look at, now or after it is made. It can be created as it is.");
  assert.deepEqual(words.found, [
    "Model: Item\\3DO\\axe.3DO is not in this client",
    "Required level: no row has 9",
    "two rows have key 260 The table is not saved with this.",
    "And 4 more.",
  ]);
  assert.equal(checkWords(check({ found: [{ kind: "file", severity: "warning", field: "model", text: "x" }] })).summary, "1 thing to look at, now or after it is made. It can be created as it is.");
  assert.equal(columnWords("special"), "Use");
  // The column a box's contents are in goes by the form's name for it, in a box's form only.
  const contents = check({ found: [{ kind: "rule", severity: "warning", field: BOX_CONTENTS, text: "x" }] });
  assert.deepEqual(checkWords(contents, true).found, ["Box contents: x"]);
  assert.deepEqual(checkWords(contents).found, ["Word24: x"]);
});

test("rows that have the new row's name are named", () => {
  const axe: NewRowSample = { row: 1, key: 259, name: "Axe" };
  assert.equal(checkWords(check({ sameName: [axe], namedSo: 1 })).named, "Another row has this name: Axe.");
  assert.equal(checkWords(check({ sameName: [axe, { ...axe, row: 2 }], namedSo: 7 })).named, "7 other rows have this name: Axe and Axe and more.");
});

test("a random box is a use, not a type: its kind lists the types that hold one, then the consumables", () => {
  const counts: NewRowKind[] = [{ kind: 1, count: 12 }, { kind: 44, count: 9, specials: [[BOX_SPECIAL, 3], [5, 6]] }, { kind: 25, count: 20, specials: [[5, 20]] }, { kind: 100, count: 4, specials: [[BOX_SPECIAL, 1]] }];
  const boxes = boxKind(counts);
  assert.equal(boxes.special, BOX_SPECIAL);
  assert.deepEqual(boxes.types.slice(0, 2), [44, 100], "the types with a box come first");
  assert.ok(boxes.types.includes(25), "a consumable type with no box yet can get the first");
  assert.equal(new Set(boxes.types).size, boxes.types.length);
  assert.equal(kindCount(boxes, counts), 4, "boxes are counted, not the types' items");
  assert.equal(typeChoices(boxes, counts)[0]!.text.endsWith("(3 of its 9 items)"), true);
  assert.equal(typeChoices(boxes, []).every((c) => c.text.endsWith("(none yet)")), true);
  const shown = kindsShown(true, NO_OWN, counts).map((k) => k.id);
  assert.equal(shown[shown.indexOf("consumables") + 1], "boxes");
  assert.equal(shown.length, itemKinds(true).length + 1);
  // A client with no box at all: the kind is there, on the consumables' types.
  assert.ok(boxKind([]).types.length > 0);
});

test("a new box copies only boxes, always gets the use, and its contents when typed", () => {
  const samples: NewRowSample[] = [{ row: 0, key: 6401, name: "Potion", special: 5 }, { row: 1, key: 6402, name: "Lucky Box", special: BOX_SPECIAL }, { row: 2, key: 6403, name: "Old", }];
  assert.deepEqual(samplesWith(samples, BOX_SPECIAL).map((s) => s.name), ["Lucky Box"]);
  assert.equal(samplesWith(samples, undefined).length, 3);
  assert.deepEqual(boxEdits(" 1007 "), [{ path: ["special"], text: "42" }, { path: [BOX_CONTENTS], text: "1007" }]);
  assert.deepEqual(boxEdits(""), [{ path: ["special"], text: "42" }], "a copied box keeps its contents");
  assert.equal(contentsWhy("", "box"), null, "a copied box keeps its list");
  assert.match(contentsWhy("", "empty") ?? "", /Give the box its contents/);
  // A kept template may be no box: what it has in that column is never taken for a list's number.
  assert.match(contentsWhy("", "template") ?? "", /Give the box its contents.*template is made a random box/);
  assert.equal(contentsWhy("12", "template"), null);
  assert.equal(contentsWhy("0", "empty"), null);
  assert.equal(contentsWhy("65535", "empty"), null);
  for (const bad of ["65536", "-1", "1.5", "ten"]) assert.match(contentsWhy(bad, "box") ?? "", /0 to 65535/, bad);
  assert.match(boxHint("box"), /stays as the copied box has it/);
  assert.match(boxHint("template"), /its contents are asked/);
  assert.ok(!/Left empty|template/.test(boxHint("empty")));
});

test("a form is looked at once it rests; the last answer stays, stale, and a late one is dropped", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    let shown: Looked | null = null;
    const show = (next: (was: Looked | null) => Looked) => void (shown = next(shown));
    const asked: { answer: (c: ReturnType<typeof check>) => void; fail: (e: unknown) => void }[] = [];
    const call = () => new Promise<ReturnType<typeof check>>((answer, fail) => asked.push({ answer, fail }));
    const settle = () => new Promise<void>((done) => setImmediate(done));
    // The first look: asked only after the rest, "looking" until then.
    const first = lookLater(300, call, show, String);
    assert.deepEqual(shown, { check: null, why: null, stale: true });
    mock.timers.tick(299);
    assert.equal(asked.length, 0, "not for each letter");
    mock.timers.tick(1);
    assert.equal(asked.length, 1);
    asked[0]!.answer(check({ id: 1 }));
    await settle();
    assert.deepEqual([shown!.check?.id, shown!.stale], [1, false]);
    first();
    // The form changes: the answer stays, stale, and one typed over is never asked.
    const typedOver = lookLater(300, call, show, String);
    assert.deepEqual([shown!.check?.id, shown!.stale], [1, true]);
    typedOver();
    mock.timers.tick(300);
    assert.equal(asked.length, 1);
    // An answer that comes after the form changed again is dropped; a refusal replaces the answer.
    const late = lookLater(300, call, show, String);
    mock.timers.tick(300);
    late();
    const last = lookLater(300, call, show, (e) => `no: ${String(e)}`);
    mock.timers.tick(300);
    asked[1]!.answer(check({ id: 2 }));
    await settle();
    assert.equal(shown!.check?.id, 1, "the late answer is not shown");
    asked[2]!.fail("taken");
    await settle();
    assert.deepEqual(shown, { check: null, why: "no: taken", stale: false });
    last();
    // A refusal stays, stale, while the form is looked at again; a late refusal is dropped as a late answer is.
    const again = lookLater(300, call, show, String);
    assert.deepEqual(shown, { check: null, why: "no: taken", stale: true });
    mock.timers.tick(300);
    again();
    asked[3]!.fail("late");
    await settle();
    assert.equal(shown!.why, "no: taken");
  } finally {
    mock.timers.reset();
  }
});

test("the form looks before it creates, sends what it looked at, and shows what was found", () => {
  const form = readFileSync("src/features/table/NewThing.tsx", "utf8");
  assert.ok(form.includes("lookLater(LOOK_AFTER_MS, () => api.tableNewRowCheck(tableId, path, form, read), setLooked, errorMessage)"), "the same form that Create sends is looked at");
  assert.ok(form.includes("onCreate(form, read)"));
  assert.ok(form.includes('template ? "template" : chosen === NONE ? "empty" : "box"'), "only a copied box keeps its contents");
  assert.ok(form.includes("<NewRowLooked looked={looked} box={use !== undefined} />"));
  const api = readFileSync("src/lib/api.ts", "utf8");
  assert.ok(/"table_create_row", \{[^}]*edits: form\.edits/.test(api), "Create sends the typed values");
  assert.ok(/"table_new_row_check", \{[^}]*edits: form\.edits/.test(api));
});
