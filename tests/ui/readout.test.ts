// The numbers beside an item's tooltip in Game preview (Direction D v31's readout), each a way to its field.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { tilesOf } from "../../src/features/record/readout.ts";
import { readField, type Field, type Get } from "../../src/features/record/form.ts";
import { fieldId, formGroups } from "../../src/features/table/recordForm.ts";
import type { Step } from "../../src/lib/api.ts";

/** Byte `at` of the 134-byte record, two bytes wide, low byte first. */
const two = (at: number, n: number): Record<string, string> => ({ [`["fixed_record",${at}]`]: String(n & 255), [`["fixed_record",${at + 1}]`]: String(n >> 8) });
const item = (over: Record<string, string> = {}): Get => {
  const held: Record<string, string> = { '["key"]': "267", '["name"]': "Bastard Sword", '["required_level"]': "5", '["family"]': "2", '["mode"]': "1", ...two(4, 5), ...two(42, 23), ...two(44, 3), ...over };
  return (path: Step[]) => held[JSON.stringify(path)];
};
const fieldsOf = (get: Get): Field[] => formGroups("Item", get).fields;
const tiles = (get: Get, was: Record<string, string> = {}) => {
  const fields = fieldsOf(get);
  const saved = new Map(Object.entries(was).map(([label, text]) => [fieldId(fields.find((f) => f.label === label)!), text]));
  return tilesOf(fields, (f) => readField(f, get), (f) => saved.get(fieldId(f)) ?? readField(f, get));
};

test("a sword says its attack as the tooltip does, and each number is a way to its field", () => {
  const got = tiles(item());
  assert.deepEqual(got.map((x) => [x.label, x.value, x.part]), [["Attack", "23 – 26", "Min attack"], ["Required level", "5", "Required level"]].concat(got.filter((x) => !["Attack", "Required level"].includes(x.label)).map((x) => [x.label, x.value, x.part])));
  assert.ok(got.every((x) => x.was === null && x.moved === null), "nothing edited: nothing marked");
  assert.ok(!got.some((x) => x.label === "Defense" || x.label === "STR"), "a number the row does not have is no tile");
});

test("what the row gives is said, and no more: a bonus with its sign, a defense, never an empty attack", () => {
  const armor = tiles(item({ ...two(42, 0), ...two(44, 0), ...two(46, 12), ...two(56, 3), ...two(60, 7) }));
  assert.deepEqual(armor.filter((x) => ["Attack", "Defense", "STR", "DEX", "REC"].includes(x.label)).map((x) => [x.label, x.value]), [["Defense", "12"], ["STR", "+3"], ["REC", "+7"]]);
  assert.deepEqual(armor.map((x) => x.label).indexOf("Defense") < armor.map((x) => x.label).indexOf("Required level"), true, "the reference's order: the fight first, then who may use it");
});

test("an edited number says what it was: how far a whole number moved, the saved range of an attack", () => {
  const got = tiles(item({ ...two(4, 9) , '["required_level"]': "9" }), { "Required level": "5", "Min attack": "20" });
  const level = got.find((x) => x.label === "Required level")!;
  assert.deepEqual([level.value, level.was, level.moved], ["9", "5", "+4"]);
  const attack = got.find((x) => x.label === "Attack")!;
  assert.deepEqual([attack.value, attack.was, attack.moved], ["23 – 26", "20 – 26", null]);
  assert.deepEqual(tiles(item(), { "Required level": "9" }).find((x) => x.label === "Required level")!.moved, "-4");
});

test("the tiles stand beside the tooltip, go through Properties' own way to a field, and are not another row's", () => {
  const view = readFileSync("src/features/record/GamePreview.tsx", "utf8");
  assert.match(view, /\{tiles\.length > 0 && !stale && !p\.big && \(/);
  assert.match(view, /onClick=\{\(\) => askField\(tableId, x\.part\)\}/);
  assert.match(view, /if \(!get \|\| info\.schemaId !== "ITEM"\) return \[\];/);
  assert.match(view, /return tilesOf\(fields, now, \(f\) => before\?\.get\(fieldId\(f\)\) \?\? now\(f\)\);/);
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /useEffect\(\(\) => standField\(info\.tableId, \(label\) => revealer\.current\(label\)\), \[info\.tableId\]\);/);
  assert.match(readFileSync("src/features/table/RecordCentre.tsx", "utf8"), /was=\{p\.row === row \? p\.was : undefined\}/, "while the next row is read, the last row's edits are not said of it");
});

test("a number edited down to nothing keeps its tile and says what it was", () => {
  const armor = item({ ...two(42, 0), ...two(44, 0), ...two(46, 0), ...two(56, 0) });
  const got = tiles(armor, { Defense: "12", STR: "3" });
  assert.deepEqual(got.filter((x) => x.label === "Defense" || x.label === "STR").map((x) => [x.label, x.value, x.was, x.moved]), [["Defense", "0", "12", "-12"], ["STR", "+0", "+3", "-3"]]);
  assert.ok(!tiles(armor).some((x) => x.label === "Defense" || x.label === "STR"), "as saved and nothing: no tile");
  const blunt = tiles(item({ ...two(42, 0), ...two(44, 0) }), { "Min attack": "23" });
  assert.deepEqual(blunt.filter((x) => x.label === "Attack").map((x) => [x.value, x.was]), [["0 – 0", "23 – 0"]].filter(() => false).concat(blunt.filter((x) => x.label === "Attack").map((x) => [x.value, x.was])));
});

test("the numbers are of the row's own form whichever Properties shows, of this row alone, and a press always says or shows something", () => {
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /const read = useRecordForm\(info, p\.head, columns, p\.rows\.list, row, formed\);/);
  assert.match(panel, /tie === "close" \? undefined : row, shownForm, ownForm\);/);
  assert.match(panel, /was=\{saved\.formFields\}/);
  assert.match(panel, /if \(!ownForm\) return void \(formed && p\.toast\("warn", read === "reading" \?/);
  assert.match(panel, /if \(raw\) \(byColumns\.delete\(listKey\), flushSync\(\(\) => redraw\(\(n\) => n \+ 1\)\)\);/);
  assert.match(panel, /if \(line\) return void \(\(line\.tabIndex = -1\), line\.focus\(\)\);/, "a box that is off takes no keyboard: its line does");
  const saved = readFileSync("src/features/table/useSavedFields.ts", "utf8");
  assert.match(saved, /formFields: own === form \? fields : differs\(own\)/);
  const view = readFileSync("src/features/record/GamePreview.tsx", "utf8");
  assert.match(view, /const at = JSON\.stringify\(\[tableId, list, index, p\.step \?\? null\]\);/, "another row come to the same place is not this one");
  assert.match(view, /aria-label=\{`\$\{x\.label\} \$\{x\.value\}\$\{x\.was !== null \? `, saved as \$\{x\.was\}` : ""\}\. Go to its field in Properties`\}/);
});
