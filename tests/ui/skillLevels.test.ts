// The levels of a skill beside each other, and one faction's kill status taken over by the other.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { CellKind, CellView, ColumnView, GridView, Step } from "../../src/lib/api.ts";
import { otherFields, put, readField, within, writeField, type Write } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import { levelRows, pasted, withBreaks } from "../../src/features/record/levelRows.ts";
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
  const levels = grid("Skill", [col("level"), col("mp_cost"), col("unknown04")], Array.from({ length: 9 }, (_, i) => [cell(String(i + 1)), cell("10"), cell("0")]));
  const stored = textIn(levels);
  const form = formOf("Skill", () => undefined);
  const groups = [...form, { name: "Other values", fields: otherFields(form, levels.columns) }];
  const rows = levelRows(groups, levels, "");
  assert.deepEqual(rows.map((r) => [r.group, r.field.label]), [["Cost and time", "MP cost"], ["Other values", "Level"], ["Other values", "Unknown04"]], "only what the level has");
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
