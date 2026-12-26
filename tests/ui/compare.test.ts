import { test } from "node:test";
import assert from "node:assert/strict";
import type { GridView } from "../../src/lib/api.ts";
import type { Field, Get } from "../../src/features/record/form.ts";
import { dragged, endsOf, fieldSays, kindName, limitsOf, measure, peersOf, statField, ticksOf, verdict } from "../../src/features/record/compare.ts";
import { itemForm, typesOf } from "../../src/features/record/item.ts";

const p = (level: number, value: number, index = 0) => ({ index, name: "x", level, value });
test("compared with the middle one within 3 levels", () => {
  assert.deepEqual(verdict(1334, 80, [p(78, 600), p(79, 872), p(80, 900), p(60, 100)], "one-handed sword"),
    { lead: "53% stronger", rest: "than the middle one-handed sword near level 80", near: 3 });
});
test("weaker, equal and alone", () => {
  assert.equal(verdict(50, 10, [p(10, 100)], "bow").lead, "50% weaker");
  assert.deepEqual(verdict(100, 10, [p(10, 100)], "bow"), { lead: "As strong", rest: "as the middle bow near level 10", near: 1 });
  assert.deepEqual(verdict(100, 10, [p(40, 1)], "bow"), { lead: "Nothing to compare with", rest: "near level 10", near: 0 });
});
test("items without the value are not peers", () => assert.equal(verdict(100, 10, [p(10, 0)], "bow").near, 0));
test("only weapons and armor are measured", () => assert.deepEqual([measure(1), measure(16), measure(30), measure(42)], ["attack", "defense", null, null]));
test("a big percentage has its separator", () => assert.equal(verdict(40_000, 10, [p(10, 100)], "bow").lead, "39,900% stronger"));

test("a kind is asked for with every type that counts as it", () => {
  assert.deepEqual(typesOf(1), [1, 45, 181]);
  assert.deepEqual(typesOf(24), [24]);
  assert.deepEqual([kindName(45), kindName(15), kindName(66), kindName(31)], ["one-handed sword", "claw", "helmet", "helmet"]);
});

/** A sword whose record is `size` bytes long, all 0. */
const sword = (size: number): Get => (path) => (path[0] === "fixed_record" ? ((path[1] as number) < size ? "0" : undefined) : path[0] === "key" ? "256" : "0");
test("the form's field is found by its place in the record, or by its column when the row has no record", () => {
  const column: Field = { label: "Attack", at: [["attack"]] };
  const groups = [...itemForm(sword(134)), { name: "Other values", fields: [column] }];
  assert.deepEqual(statField(groups, sword(134), "attack")?.at, [{ list: "fixed_record", byte: 42, size: 2 }]);
  // As the row stores it: the dot moves the attack and leaves the spread, so the highest attack goes with it.
  const attack = statField(groups, sword(134), "attack")!;
  assert.deepEqual([attack.label, attack.holds, attack.over], ["Min attack", undefined, undefined]);
  assert.equal(statField(groups, sword(134), "attack"), attack, "the same object each time: the chart's handlers hold it");
  assert.deepEqual(statField(groups, sword(134), "defense")?.at, [{ list: "fixed_record", byte: 46, size: 2 }]);
  assert.equal(statField(groups, sword(0), "attack"), column);
  assert.equal(statField(groups, sword(0), "defense"), undefined);
});

test("the dot stays within 0 to 65,535 and what every place of the field takes", () => {
  const types: Record<string, string> = { small: "ubyte", signed: "short", wide: "int" };
  const of = (f: Partial<Field>) => limitsOf({ label: "", at: [], ...f }, () => "0", (path) => types[String(path[0])]);
  assert.deepEqual(of({ at: [{ list: "fixed_record", byte: 42, size: 2 }] }), [0, 65535]);
  assert.deepEqual(of({ at: [["signed"]] }), [0, 32767]);
  assert.deepEqual(of({ at: [["wide"], { list: "fixed_record", byte: 1, size: 1 }] }), [0, 255]);
  assert.deepEqual(of({ at: [["wide"]] }), [0, 65535]);
  assert.deepEqual(of({ at: [["small"]], range: [5, 1000] }), [5, 255]);
});

test("a drag gives whole numbers inside the chart and the limits, and none without movement", () => {
  const ends = endsOf([872, 1334], [80]);
  assert.deepEqual(ends, { top: 1334 * 1.15, last: 80 });
  assert.equal(dragged(1334, 0, 120, ends.top, [0, 65535]), 1334);
  assert.equal(dragged(1334, 60, 120, ends.top, [0, 65535]), 567);
  assert.equal(dragged(1334, 900, 120, ends.top, [0, 65535]), 0);
  assert.equal(dragged(1334, -900, 120, ends.top, [0, 65535]), Math.floor(ends.top));
  assert.equal(dragged(65000, -900, 120, endsOf([65000], []).top, [0, 65535]), 65535);
  assert.equal(dragged(7, 0, 0, 10, [0, 65535]), 7);
});

test("a held drag goes on only while the field says what the drag left there", () => {
  assert.equal(fieldSays(1562, undefined), "1562");
  // Another way to write the same number, put right when the field is left, is no change.
  assert.deepEqual([fieldSays(16, "0x10"), fieldSays(16, " 016")], ["16", "16"]);
  // Text that is not in the draft is.
  assert.deepEqual([fieldSays(1562, "1562x"), fieldSays(1562, ""), fieldSays(1562, "70000")], ["1562x", "", "70000"]);
});

test("the height's numbers are round, and each is there once", () => {
  assert.deepEqual(ticksOf(1534), [380, 770, 1150]);
  assert.deepEqual(ticksOf(23), [6, 12, 17]);
  assert.deepEqual(ticksOf(1.15), [1]);
});

test("peers come from the list's own columns, wherever they are", () => {
  const row = (index: number, name: string | undefined, level: string, defense: string) => ({ index, step: index, label: `#${index}`, name, cells: [{ text: defense }, { text: "9" }, { text: level }] });
  const view = { columns: [{ key: "defense" }, { key: "attack" }, { key: "required_level" }], rows: [row(4, "Cap", "12", "30"), row(9, undefined, "15", "31"), row(11, "Empty", "15", "0")] } as unknown as GridView;
  assert.deepEqual(peersOf(view, "defense"), [{ index: 4, name: "Cap", level: 12, value: 30 }, { index: 9, name: "#9", level: 15, value: 31 }]);
  assert.deepEqual(peersOf({ ...view, columns: [] }, "defense"), []);
});
