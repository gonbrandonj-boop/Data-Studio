// The levels of a skill beside each other, and one faction's kill status taken over by the other.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { CellKind, CellView, ColumnView, GridView, Step } from "../../src/lib/api.ts";
import { otherFields, put, readField, within, writeField, type Write } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import { barsOf, firstDrawn, levelRows, numbersOf, pasted, spanSaid, withBreaks } from "../../src/features/record/levelRows.ts";
import { differences } from "../../src/features/record/factionDiff.ts";

const cell = (text: string, kind: CellKind = "integer"): CellView => ({ text, kind, absent: false, editable: true });
const col = (key: string, kind: CellKind = "integer", ty = "ushort"): ColumnView => ({ key, step: key, ty, kind, editable: true, note: "", fixedLen: null });
const grid = (typeName: string, columns: ColumnView[], rows: CellView[][]) =>
  ({ path: [], kind: "tables", typeName, columns, count: rows.length, matched: rows.length, search: [], rows: rows.map((cells, i) => ({ index: i, step: i, label: String(i), cells })), growable: false, identity: null, protectedFields: [] }) as unknown as GridView;

/** The stored texts of a record whose `levels` are the rows of `list`. */
const textIn = (list: GridView) => ([, row, key, item]: Step[]) => {
  const text = list.rows[row as number]?.cells[list.columns.findIndex((c) => c.key === key)]?.text;
  return item === undefined ? text : text?.split(" ")[item as number];
};

test("every value of a skill's form is one row, and an edit of level 7 is level 7's alone", () => {
  const levels = grid("Skill", [col("level"), col("mp_cost"), col("tactic_zone_bound")], Array.from({ length: 9 }, (_, i) => [cell(String(i + 1)), cell("10"), cell("0")]));
  const stored = textIn(levels);
  const form = formOf("Skill", () => undefined);
  const groups = [...form, { name: "Other values", fields: otherFields(form, levels.columns) }];
  const rows = levelRows(groups, levels, "");
  assert.deepEqual(rows.map((r) => [r.group, r.field.label]), [["Cost and time", "MP cost"], ["Other values", "Level"], ["Other values", "Tactic zone bound"]], "only what the level has");
  assert.deepEqual(levelRows(groups, levels, "mp").map((r) => r.field.label), ["MP cost"]);
  const seventh = within(["levels", 6], rows[0]!.field);
  const draft = put(new Map<string, Write>(), stored, writeField(seventh, stored, "25"));
  assert.deepEqual([...draft.values()], [{ path: ["levels", 6, "mp_cost"], text: "25" }]);
  assert.equal(readField(within(["levels", 5], rows[0]!.field), stored), "10");
});

test("cells pasted from a spreadsheet go right over the levels and down over the values", () => {
  assert.deepEqual(pasted("5\t6\r\n7\t8\r\n", { row: 1, level: 2 }, { rows: 4, levels: 5 }), {
    cells: [{ row: 1, level: 2, text: "5" }, { row: 1, level: 3, text: "6" }, { row: 2, level: 2, text: "7" }, { row: 2, level: 3, text: "8" }], left: 0,
  });
  assert.deepEqual(pasted("1\t2\t3", { row: 0, level: 3 }, { rows: 1, levels: 5 }), { cells: [{ row: 0, level: 3, text: "1" }, { row: 0, level: 4, text: "2" }], left: 1 }, "past the last level is counted, not dropped in silence");
  assert.equal(pasted("5\r\n", { row: 0, level: 0 }, { rows: 1, levels: 1 }), null, "one value is the box's own paste");
  const box = (text: string, lines = false) => pasted(text, { row: 0, level: 0 }, { rows: 9, levels: 9 }, lines);
  assert.deepEqual(box('"one\r\ntwo"\t"say ""hi"""\r\n7\t"so"\r\n')?.cells.map((c) => [c.row, c.level, c.text]), [[0, 0, "one\r\ntwo"], [0, 1, 'say "hi"'], [1, 0, "7"], [1, 1, '"so"']], "quoted cells as a spreadsheet writes them");
  assert.deepEqual(box('"one\ntwo"\n', true)?.cells, [{ row: 0, level: 0, text: "one\ntwo" }], "one cell of two lines loses its quotes");
  assert.equal(box("one\ntwo", true), null, "lines of one description");
  assert.equal(box("one\ntwo")?.cells.length, 2);
  assert.equal(box('"so"'), null);
  assert.deepEqual([withBreaks("a\r\nb", "c\nd"), withBreaks("a", "c\nd")], ["c\r\nd", "c\nd"]);
  assert.equal(pasted("", { row: 0, level: 0 }, { rows: 1, levels: 1 }), null);
});

test("the other faction's values are the writes that make both the same, its own rows untouched", () => {
  const columns = [col("slot", "integer", "uint"), col("bless_value", "integer", "uint"), col("index", "integer", "uint"), col("bonuses", "numbers", "[uint]")];
  const level = (slot: string, bless: string, bonuses: string) => [cell(slot), cell(bless), cell("0"), cell(bonuses, "numbers")];
  const light = grid("KillStatusLevel", columns, [level("0", "0", "0 0 0"), level("1", "150", "0 5 0")]);
  const fury = grid("KillStatusLevel", columns, [level("0", "0", "0 0 0"), level("1", "200", "0 7 9")]);
  const found = differences(light, fury, textIn(light));
  assert.ok("changes" in found);
  assert.deepEqual(found.changes.map((c) => [c.level, c.field.label, c.now, c.next, c.field.at[0]]), [
    [2, "Blessing needed", "150", "200", ["levels", 1, "bless_value"]],
    [2, "Max HP", "5", "7", ["levels", 1, "bonuses", 1]],
    [2, "Max MP", "0", "9", ["levels", 1, "bonuses", 2]],
  ]);
  assert.deepEqual(differences(light, light, textIn(light)), { changes: [] });
  const moved = grid("KillStatusLevel", columns, [level("4", "0", "0 0 0"), level("9", "150", "0 5 0")]);
  assert.deepEqual(differences(light, moved, textIn(light)), { changes: [] }, "where a level is is not copied");
  const short = grid("KillStatusLevel", columns, [level("0", "0", "0 0 0")]);
  assert.ok("why" in differences(light, short, () => undefined), "another number of levels is refused");
});

test("all levels take the whole window, and their table scrolls inside it so its sideways bar stays in sight", () => {
  const read = (name: string) => readFileSync(new URL(`../../src/features/record/${name}`, import.meta.url), "utf8");
  const editor = read("RecordEditor.tsx");
  assert.match(editor, /p\.models && !levels &&/);
  assert.match(editor, /levels && "flex flex-col"/);
  const table = read("SkillLevels.tsx");
  assert.match(table, /min-h-0 flex-1 overflow-auto/);
  assert.doesNotMatch(table, /100vh/, "a guessed height hid the bar below the window");
});

test("a value is drawn over the levels only where every level's is a number, and the first drawn is one that moves", () => {
  assert.deepEqual(numbersOf(["5", "16", undefined, "27"]), [5, 16, null, 27], "a level without the value is a gap, not a nought");
  assert.equal(numbersOf(["5", "Lv2"]), null, "a text is not drawn");
  assert.equal(numbersOf(["0", "0", undefined]), null, "noughts alone draw nothing");
  assert.deepEqual(numbersOf(["-3", "1.5"]), [-3, 1.5]);
  const rows = [
    { name: "Name", numbers: null },
    { name: "Level exists", numbers: [1, 2, 3] },
    { name: "Skill points", numbers: [2, 2, 2] },
    { name: "Required level", numbers: [5, 16, 27] },
    { name: "MP cost", numbers: [10, 12, 14] },
  ];
  assert.equal(firstDrawn(rows, null), 3, "not the levels' own count, not a value that never moves");
  assert.equal(firstDrawn(rows, "MP cost"), 4, "the one last chosen, by its name");
  assert.equal(firstDrawn(rows, "Name"), 3, "a name that cannot be drawn is not taken");
  assert.equal(firstDrawn(rows.slice(0, 3), null), 1, "with none that moves otherwise, the first that can be drawn");
  assert.equal(firstDrawn([rows[0]!], null), -1);
});

test("a bar is as tall as its number beside the largest, and the header says where the value starts and ends", () => {
  assert.deepEqual(barsOf([65, 91, 120, 154, 200]), [33, 46, 60, 77, 100]);
  assert.deepEqual(barsOf([0, null, 1, 1000]), [0, 0, 3, 100], "a number that is not 0 always shows");
  assert.deepEqual(barsOf([-50, 25]), [100, 50], "by size");
  assert.deepEqual(barsOf([null, null]), [0, 0]);
  assert.equal(spanSaid([5, 16, 27, 0], [true, true, true, false]), "5 to 27 over 3 levels", "a level that does not exist is left out");
  assert.equal(spanSaid([2, 2], [true, true]), "2 at each of 2 levels");
  assert.equal(spanSaid([1200], [true]), "1,200 at its one level");
  assert.equal(spanSaid([null], [true]), "No level that exists has this value");
});

test("the progression draws the draft and writes nothing", () => {
  const levels = readFileSync(new URL("../../src/features/record/SkillLevels.tsx", import.meta.url), "utf8");
  assert.match(levels, /const shown = \(f: Field\) => form\.typed\.get\(idOf\(f\)\)\?\.text \?\? readField\(f, form\.get\);/, "a typed number moves its bar");
  assert.match(levels, /field\.control \|\| field\.options \|\| names\(row\) \? null : numbersOf\(/, "a flag, a picture, a choice and a number that names something are not amounts");
  const chart = readFileSync(new URL("../../src/features/record/LevelProgression.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(chart, /form\.|\.type\(|settle\(/, "it has no hand on the form");
  assert.match(chart, /onClick=\{\(\) => p\.pick\(drawn\.row, i\)\}/);
});
