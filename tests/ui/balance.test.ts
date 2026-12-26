// "Balance" under a record's model (src/features/record/balanceRules.ts, Balance.tsx): one number of the selected
// row among the others of its kind, by level, with the middle value.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { BALANCE_BARS, barsOf, comparedSaid, drawn, groupFilter, heightOf, levelKeyOf, medianOf, metricsOf, metricsWith, nth, typeOfRow } from "../../src/features/record/balanceRules.ts";
import { STRIP_KEPT, stripTabOf, stripTabs } from "../../src/features/record/previewRules.ts";
import type { ColumnView, RowView } from "../../src/lib/api.ts";

const col = (key: string): ColumnView => ({ key, ty: "u16", kind: "integer", editable: true, note: "", fixedLen: null }) as ColumnView;
const COLS = [col("key"), col("required_level"), col("attack"), col("attack_spread"), col("defense"), col("record4c")];
const row = (index: number, name: string, cells: (number | string)[], more: Partial<RowView> = {}): RowView =>
  ({ index, label: String(index), name, cells: cells.map((c) => ({ text: String(c) })), ...more }) as RowView;
const ROWS = [
  row(0, "Long Sword", [257, 1, 19, 2, 0, 100]),
  row(1, "Bastard Sword", [258, 5, 23, 3, 0, 3700]),
  row(2, "???", [259, 0, 0, 0, 0, 0], { namePlaceholder: true }),
  row(3, "Gladius", [260, 3, 21, 2, 0, 900]),
];

test("the numbers to balance by are the Lineup's own, the level after the rest", () => {
  const item = metricsOf("ITEM").map((s) => s.id);
  assert.equal(item[0], "attack");
  assert.equal(item.at(-1), "required_level");
  assert.ok(item.includes("attack_most") && item.includes("record4c") && item.includes("quality"));
  assert.deepEqual(metricsOf("MONS").map((s) => s.id), ["hp", "movement_speed", "level"]);
  assert.deepEqual(metricsOf("SKIL"), []);
  assert.equal(levelKeyOf("ITEM"), "required_level");
  assert.equal(levelKeyOf("MONS"), "level");
});

test("an item is compared with its own type unless all are asked for; a monster with its whole list", () => {
  assert.equal(typeOfRow(ROWS[0]!, COLS), 1);
  assert.equal(typeOfRow(row(9, "x", [3001 >> 0]), [col("key")]), 3001 >> 8);
  assert.equal(typeOfRow(row(9, "x", [7]), [col("type")]), 7);
  assert.equal(typeOfRow(row(9, "x", [7]), [col("level")]), null);
  assert.equal(groupFilter("ITEM", 1, false), "type=1");
  assert.equal(groupFilter("ITEM", 1, true), "");
  assert.equal(groupFilter("ITEM", null, false), "");
  assert.equal(groupFilter("MONS", 1, false), "");
});

test("the bars are the named rows that have the number, by level then by place; the selected row is always one", () => {
  const attack = metricsOf("ITEM").find((s) => s.id === "attack")!;
  assert.deepEqual(barsOf(ROWS, COLS, attack, "required_level").map((b) => [b.name, b.level, b.value]), [["Long Sword", 1, 19], ["Gladius", 3, 21], ["Bastard Sword", 5, 23]]);
  assert.deepEqual(barsOf(ROWS, COLS, attack, "required_level", 2).map((b) => b.index), [2, 0, 3, 1], "a row without a name is kept when it is the one selected");
  const most = metricsOf("ITEM").find((s) => s.id === "attack_most")!;
  assert.deepEqual(barsOf(ROWS, COLS, most, "required_level").map((b) => b.value), [21, 23, 26], "the most a weapon hits is its attack and its spread");
  // A number the list has no column for gives no bars; one that is 0 in every row is not offered.
  assert.deepEqual(barsOf(ROWS, COLS, metricsOf("ITEM").find((s) => s.id === "str")!, "required_level"), []);
  assert.deepEqual(metricsWith(metricsOf("ITEM"), ROWS, COLS).map((s) => s.id), ["attack", "attack_most", "record4c", "required_level"]);
});

test("the middle value, the bars drawn where they do not all fit, and a bar's height", () => {
  assert.equal(medianOf([]), 0);
  assert.equal(medianOf([5]), 5);
  assert.equal(medianOf([9, 1, 5]), 5);
  assert.equal(medianOf([1, 2, 3, 10]), 2.5);
  const many = Array.from({ length: 500 }, (_, i) => ({ index: i, name: `n${i}`, level: i, value: i }));
  const few = drawn(many, 333);
  assert.ok(few.length <= BALANCE_BARS + 1 && few.length >= BALANCE_BARS / 2);
  assert.ok(few.some((b) => b.index === 333), "the selected row's bar is never thinned away");
  assert.deepEqual(drawn(many.slice(0, 20), null), many.slice(0, 20));
  assert.equal(heightOf(50, 100), 50);
  assert.equal(heightOf(1, 1000), 4, "a value above 0 is never drawn as nothing");
  assert.equal(heightOf(0, 100), 3);
  assert.equal(heightOf(5, 0), 3);
});

test("what is compared is said, and so is what was left out", () => {
  assert.equal(comparedSaid(1, 1, 1, 1), "1 record · By level");
  assert.equal(comparedSaid(64, 64, 80, 80), "64 records · By level");
  assert.equal(comparedSaid(500, 126, 500, 500), "500 records · By level · every 4th drawn");
  assert.equal(comparedSaid(240, 120, 240, 240), "240 records · By level · every 2nd drawn");
  assert.deepEqual([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 111].map(nth), ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "111th"]);
  assert.equal(comparedSaid(1900, 136, 2000, 16949), "1,900 records · By level · every 14th drawn · the first 2,000 of 16,949 rows read");
});

test("the strip under the model: an item has the game's tooltip and Balance, a monster Balance alone, another list none", () => {
  assert.deepEqual(stripTabs("ITEM", metricsOf("ITEM").length), ["preview", "balance"]);
  assert.deepEqual(stripTabs("MONS", metricsOf("MONS").length), ["balance"]);
  assert.deepEqual(stripTabs("SKIL", metricsOf("SKIL").length), []);
  assert.equal(stripTabOf(null, ["preview", "balance"]), "preview", "at the first run the game's tooltip, as before");
  assert.equal(stripTabOf("balance", ["preview", "balance"]), "balance");
  assert.equal(stripTabOf("preview", ["balance"]), "balance", "a tab the list has not is not shown");
  assert.equal(stripTabOf("nonsense", ["preview", "balance"]), "preview");
  assert.equal(stripTabOf("balance", []), null);
  assert.equal(STRIP_KEPT, "studio.record.strip");
});

test("Balance reads and changes nothing; a bar shows its row; the bars are one tab stop", () => {
  const read = (path: string) => readFileSync(path, "utf8");
  const view = read("src/features/record/Balance.tsx");
  assert.doesNotMatch(view, /api\.(tableSet|tableEdit|tableApply|stage|save)|invoke\(/, "it changes nothing");
  assert.match(view, /api\.tableView\(info\.tableId, list, 0, BALANCE_ROWS, filter, \[\]\)/);
  assert.match(view, /\[key, edited, p\.revision\]/, "it follows the row's kind, every edit of the table and a file read anew");
  assert.match(view, /onClick=\{\(\) => !current && p\.onShow\?\.\(b\.index\)\}/);
  assert.match(view, /tabIndex=\{b\.index === stop \? 0 : -1\}/);
  assert.match(view, /aria-current=\{current \? "true" : undefined\}/);
  assert.match(view, /role="alert"[^>]*>The rows to compare with could not be read: \{failed\}/);
  // The way to a row goes by its place in the view shown; a row the filter hides is said, not jumped past.
  const editor = read("src/features/TableEditor.tsx");
  assert.match(editor, /show: \(index\) => void api\.tablePositions\(tableId, path, filter, sortKeys, \[index\]\)\.then\(\(\[at\]\) => \(at == null \? toast\("info", "That row is not among the rows shown: clear the filter to go to it"\) : showRow\(at\)\)/);
  const strip = read("src/features/record/StageStrip.tsx");
  assert.match(strip, /role="tablist"/);
  assert.match(strip, /if \(folded\) \(setFolded\(false\), keep\(PREVIEW_KEPT, keptOfFolded\(false\)\)\);/, "a tab asked for is shown");
});

test("a failure, a tooltip and an id belong to what they were read or made for", () => {
  const read = (path: string) => readFileSync(path, "utf8");
  assert.match(read("src/features/record/Balance.tsx"), /const failed = fault\?\.key === key \? fault\.message : null;/, "another group's failure is not shown for this one");
  const tip = read("src/features/record/GamePreview.tsx");
  assert.match(tip, /const stale = !failed && read\?\.at !== at;/);
  assert.match(tip, /aria-busy=\{stale \|\| undefined\}/, "the tooltip of the row before is drawn pale until this row's is read");
  const strip = read("src/features/record/StageStrip.tsx");
  assert.match(strip, /const id = useId\(\);/);
  assert.doesNotMatch(strip, /id="strip-/, "two record views side by side do not share ids");
});

test("Models beside the strip's tabs asks the table for the Lineup of the row, as the rail's Lineup does", () => {
  const strip = readFileSync("src/features/record/StageStrip.tsx", "utf8");
  assert.match(strip, /<button type="button" data-strip-models title="Models: this row beside others in the Lineup, model by model" onClick=\{\(\) => askLineup\(info\.tableId\)\}/);
  assert.match(readFileSync("src/features/table/usePick.ts", "utf8"), /useLineupAsk\(info\.tableId, \(\) => \{/, "the table answers it, and says why where its rows have no models");
});
