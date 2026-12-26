// The Lineup's rules (src/features/lineup/rules.ts) and the places that lead to it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { ColumnView, RowView } from "../../src/lib/api";
import { barOf, deltaOf, fill, filledSaid, linesOf, monsterFilter, numberOf, pagesOf, replaced, searchable, SLOTS } from "../../src/features/lineup/rules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const columns = ["required_level", "attack", "attack_spread", "defense", "resistance", "str"].map((key) => ({ key }) as ColumnView);
const row = (index: number, cells: (number | null)[]): RowView => ({ index, step: index, label: String(index), cells: cells.map((v) => ({ text: v === null ? "0" : String(v), absent: v === null })) } as unknown as RowView);

test("the slots open full: the selected rows first, then the rows next to them, each once", () => {
  assert.equal(SLOTS, 4);
  assert.deepEqual(fill([5], 100), [5, 6, 7, 8], "one row: the three that follow it");
  assert.deepEqual(fill([5, 9], 100), [5, 9, 10, 11]);
  assert.deepEqual(fill([2, 3, 4, 5, 6, 7], 100), [2, 3, 4, 5], "more than four: the first four");
  assert.deepEqual(fill([98], 100), [98, 99, 97, 96], "at the list's end: the rows before it");
  assert.deepEqual(fill([1, 1, 2], 100), [1, 2, 3, 4], "a row stands once");
  assert.deepEqual(fill([0], 2), [0, 1, null, null], "a list shorter than the page leaves slots empty");
  assert.deepEqual(fill([], 10), [null, null, null, null]);
  assert.deepEqual(fill([40, -1, 2.5], 10), [null, null, null, null], "a row the list does not have is no row");
  assert.deepEqual(fill([0], 100, [10, 11]), [0, 10, 11, 12], "rows with a name of their own stand before the \"???\" ones that follow");
  assert.deepEqual(fill([0, 10], 100, [10, 0, 200, 12]), [0, 10, 12, 13], "a named row stands once, and only if the list has it");
});

test("a row put in a slot stands once: one that stood elsewhere changes places", () => {
  assert.deepEqual(replaced([1, 2, 3, 4], 1, 9), [1, 9, 3, 4]);
  assert.deepEqual(replaced([1, 2, 3, 4], 1, 4), [1, 4, 3, 2], "slot 4's row goes to slot 2, and slot 2's to slot 4");
  assert.deepEqual(replaced([1, 2, 3, 4], 2, 3), [1, 2, 3, 4], "its own row: nothing moves");
  assert.deepEqual(replaced([1, 2, null, null], 2, 1), [null, 2, 1, null], "into an empty slot: the old one is empty");
});

test("an item's numbers: the most a weapon hits is its attack and its spread; what no row has is left out", () => {
  const pages = pagesOf("ITEM");
  assert.deepEqual(pages.map((p) => p.label), ["Combat", "Bonuses", "Economy"]);
  assert.deepEqual(pagesOf("MONS").map((p) => p.stats.map((s) => s.label)), [["Level", "HP", "Move speed"]]);
  assert.deepEqual(pagesOf("NPCQ"), [], "a list of models alone has no numbers");
  const rows = [row(1, [70, 24, 9, 0, null, 2]), row(2, [10, 27, 12, 0, null, 20]), null, row(4, [16, 4, 5, 0, null, 32])];
  const lines = linesOf(pages[0]!, rows, columns);
  assert.deepEqual(lines.map((l) => [l.stat.label, l.values, l.most]), [
    ["Level", [70, 10, null, 16], 70],
    ["Min attack", [24, 27, null, 4], 27],
    ["Max attack", [33, 39, null, 9], 39],
  ], "defense is 0 in all and resistance is left out by every row: neither is lined up");
  assert.deepEqual(linesOf(pages[1]!, rows, columns).map((l) => l.stat.label), ["Str"], "a column the list does not have is no line");
  assert.equal(numberOf(rows[0]!, columns, "resistance"), null, "a value the row leaves out is not 0");
  assert.equal(numberOf(rows[0]!, columns, "nothing"), null);
});

test("a bar is as long as its number against the largest; a difference is said against the reference", () => {
  assert.equal(barOf(39, 39), 100);
  assert.equal(barOf(9, 39), 23);
  assert.equal(barOf(1, 5000), 2, "a number above 0 is never drawn as nothing");
  assert.equal(barOf(0, 39), 0);
  assert.equal(barOf(null, 39), 0);
  assert.equal(barOf(3, 0), 0);
  assert.equal(deltaOf(27, 24), "+3");
  assert.equal(deltaOf(4, 24), "−20");
  assert.equal(deltaOf(24, 24), "=");
  assert.equal(deltaOf(null, 24), null);
  assert.equal(deltaOf(24, null), null);
});

test("the words that find a monster; which lists can be searched; what the page says it chose itself", () => {
  assert.equal(monsterFilter("  "), "");
  assert.equal(monsterFilter("wolf"), 'display_name~"wolf"');
  assert.equal(monsterFilter('the "big" one'), 'display_name~"the ""big"" one"');
  assert.equal(monsterFilter("217"), 'mob_id=217 || display_name~"217"');
  assert.ok(searchable("ITEM") && searchable("MONS") && !searchable("NPCQ"));
  assert.match(filledSaid(1)!, /^Slots 2 to 4 are the rows next to the selected one in the table/);
  assert.match(filledSaid(3)!, /^Slot 4 is the rows next to the selected ones/);
  assert.equal(filledSaid(4), null, "four selected rows: the page chose none");
});

test("the rail's Lineup and its command ask the table in front; the page reads and writes nothing", () => {
  const go = read("src/components/frame/railGo.ts");
  assert.match(go, /if \(front\?\.kind === "table" && front\.tableId !== undefined\) return askLineup\(front\.tableId\);/);
  assert.match(read("src/features/commands.ts"), /"go\.lineup": \(\) => railGo\("lineup"\),/);
  const pick = read("src/features/table/usePick.ts");
  assert.match(pick, /useLineupAsk\(info\.tableId, \(\) => \{/);
  assert.match(pick, /if \(!head \|\| !stagedList\(info, head\)\) return a\.toast\("warn", "Lineup stands rows with models side by side/, "a list without models says so");
  assert.match(pick, /a\.rowIndexes\(\)\.then\(\(rows\) => openLineup\(info\.tableId, list, rows\.length > 0 \? rows : \[row\.index\], count\)\)\.catch\(/, "the selected rows, or the active one");
  assert.match(read("src/features/lineup/ask.ts"), /showLineup\(\{ tableId, list, slots: fill\(chosen, count, named\), chosen: Math\.min\(chosen\.length, SLOTS\) \}\);/);
  const page = read("src/features/lineup/LineupLayer.tsx");
  assert.doesNotMatch(page, /api\.(?!tableView\b)\w+\(/, "the page's only call reads rows");
  assert.doesNotMatch(page, /\brun\(|tableSet|tableEdit|invoke\(/);
  assert.match(page, /useEffect\(\(\) => useApp\.subscribe\(\(s, was\) => void \(s\.activeTab !== was\.activeTab && close\(\)\)\), \[close\]\);/, "a tab chosen in the title line closes it");
  // One stage of several: the page's tools are for all of them, and the stage's own stay away.
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /tools \? optionsOf\(display, cull\) : bare \? optionsOf\(bare\.display, cull\) : cull \? OPTIONS : BOTH_SIDES/, "without `bare` and `tools` the stage draws as before");
});
