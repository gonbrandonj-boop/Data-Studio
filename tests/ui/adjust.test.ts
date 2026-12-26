// "Balance by level" (src/features/record/adjustRules.ts, BalanceAdjust.tsx; Direction D v31's balance6): the curve
// of five points, what each row would hold and why a row is left as it is, the parts written as one change of the
// table, and that the window writes through the table's own way to change, once.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { adjustable, allOut, anyFree, changing, fits, FLAT, someOut, levelAt, levelsOf, partsOf, percentAt, pointPut, PRESETS, proposedAt, proposedSaid, putsOf, samePoints, samplesOf, signed, spanOf, tallySaid, topOf, windowOf, type Points } from "../../src/features/record/adjustRules.ts";
import { metricsOf } from "../../src/features/record/balanceRules.ts";
import type { ColumnView, RowView } from "../../src/lib/api.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const col = (key: string, more: Partial<ColumnView> = {}): ColumnView => ({ key, ty: "ushort", kind: "integer", editable: true, note: "", fixedLen: null, ...more }) as ColumnView;
const COLS = [col("key"), col("required_level"), col("attack"), col("attack_spread"), col("defense"), col("record4c", { ty: "uint" }), col("slots", { ty: "ubyte" })];
const row = (index: number, name: string, cells: (number | string)[], more: Partial<RowView> = {}): RowView =>
  ({ index, step: index, label: String(index), name, cells: cells.map((c) => ({ text: String(c) })), ...more }) as RowView;
const ROWS = [
  row(0, "Long Sword", [257, 1, 20, 4, 0, 100, 1]),
  row(1, "Bastard Sword", [258, 5, 40, 10, 0, 3700, 2]),
  row(2, "???", [259, 0, 0, 0, 0, 0, 0], { namePlaceholder: true }),
  row(3, "Gladius", [260, 9, 100, 0, 0, 900, 200]),
  row(4, "Odd", [261, "", 30, 2, 0, 50, 0]),
];
const stat = (id: string) => metricsOf("ITEM").find((s) => s.id === id)!;
const NONE = new Set<number>();
const of = (id: string, points: Points, skip: ReadonlySet<number> = NONE, editable = true, cols = COLS) => {
  const span = spanOf(levelsOf(ROWS, cols, stat(id), "required_level"));
  return samplesOf(ROWS, cols, stat(id), "required_level", points, span, skip, editable);
};

test("the curve stands over the rows' levels in four equal parts of whole levels, and is read off in straight lines", () => {
  assert.deepEqual(spanOf([1, 5, 9]), { lo: 1, hi: 9 });
  assert.deepEqual(spanOf([1, 5, 10]), { lo: 1, hi: 13 }, "a round end at or above the most");
  assert.deepEqual(spanOf([7]), { lo: 7, hi: 11 }, "one level: four levels wide, never none");
  assert.deepEqual(spanOf([null, 2.5]), { lo: 0, hi: 4 }, "no whole level at all");
  const span = { lo: 1, hi: 9 };
  assert.deepEqual([0, 1, 2, 3, 4].map((i) => levelAt(span, i)), [1, 3, 5, 7, 9]);
  const late: Points = [0, 0, 8, 18, 28];
  assert.equal(percentAt(late, span, 1), 0);
  assert.equal(percentAt(late, span, 5), 8);
  assert.equal(percentAt(late, span, 6), 13, "half way between two points");
  assert.equal(percentAt(late, span, 9), 28);
  assert.equal(percentAt(late, span, 60), 28, "beyond the last point: the last point's");
  assert.equal(percentAt(late, span, -3), 0);
});

test("a point is a whole percent between 50 less and 50 more, and the ready shapes are the design's four", () => {
  assert.deepEqual(pointPut(FLAT, 2, 12.6), [0, 0, 13, 0, 0]);
  assert.deepEqual(pointPut(FLAT, 0, 90), [50, 0, 0, 0, 0]);
  assert.deepEqual(pointPut(FLAT, 4, -90), [0, 0, 0, 0, -50]);
  assert.deepEqual(pointPut([1, 2, 3, 4, 5], 1, Number.NaN), [1, 2, 3, 4, 5], "no number moves nothing");
  assert.deepEqual(PRESETS.map(([name]) => name), ["Flat", "Early boost", "Midgame boost", "Late boost"]);
  assert.deepEqual(PRESETS[2]![1], [0, 12, 26, 12, 0]);
  assert.ok(samePoints(PRESETS[0]![1], FLAT) && !samePoints(PRESETS[1]![1], FLAT));
  assert.deepEqual([12, 0, -8].map(signed), ["+12", "0", "−8"]);
});

test("the numbers to adjust are the Balance tab's own, without the level they are adjusted by", () => {
  const ids = adjustable("ITEM").map((s) => s.id);
  assert.ok(ids.includes("attack") && ids.includes("attack_most") && ids.includes("record4c"));
  assert.ok(!ids.includes("required_level"));
  assert.ok(!adjustable("MONS").some((s) => s.id === "level"));
  assert.deepEqual(adjustable("NOPE"), []);
});

test("each row gets its own value times the curve at its level, rounded; a flat curve changes nothing", () => {
  const flat = of("record4c", FLAT);
  assert.deepEqual(flat.map((s) => s.name), ["Long Sword", "Bastard Sword", "Gladius", "Odd"], "by level, then by place, a row without a level last; a row without a name is no record");
  assert.equal(changing(flat).length, 0);
  assert.equal(tallySaid(flat), "0 changes · 1 protected · 0 excluded");
  const late = of("record4c", [0, 0, 10, 0, 50]);
  const by = Object.fromEntries(late.map((s) => [s.name, s]));
  assert.equal(by["Long Sword"]!.proposed, 100);
  assert.equal(by["Bastard Sword"]!.proposed, 4070, "level 5 of 1 to 9: the middle point's 10 %");
  assert.equal(by["Gladius"]!.proposed, 1350);
  assert.deepEqual(by["Gladius"]!.puts, [{ key: "record4c", value: 1350 }]);
  assert.equal(by["Odd"]!.reason, "Invalid", "a row without a level stays as it is");
  assert.equal(changing(late).length, 2);
  assert.equal(tallySaid(late), "2 changes · 1 protected · 0 excluded");
  // A row taken out by hand keeps its value and is counted as excluded.
  const out = of("record4c", [0, 0, 10, 0, 50], new Set([3]));
  assert.equal(tallySaid(out), "1 change · 1 protected · 1 excluded");
  assert.equal(proposedSaid(out.find((s) => s.index === 3)!), "Excluded");
  assert.equal(proposedSaid(out.find((s) => s.index === 1)!), "4,070");
  assert.equal(proposedSaid(out.find((s) => s.index === 4)!), "Invalid");
});

test("an item's lowest attack moves under a highest that stays, and its highest is written as its distance", () => {
  const get = (cells: Record<string, number>) => (key: string) => cells[key] ?? null;
  assert.deepEqual(putsOf(stat("attack"), 45, get({ attack: 40, attack_spread: 10 })), [{ key: "attack", value: 45 }, { key: "attack_spread", value: 5 }]);
  assert.equal(putsOf(stat("attack"), 51, get({ attack: 40, attack_spread: 10 })), "Above max");
  assert.deepEqual(putsOf(stat("attack_most"), 60, get({ attack: 40, attack_spread: 10 })), [{ key: "attack_spread", value: 20 }]);
  assert.equal(putsOf(stat("attack_most"), 39, get({ attack: 40, attack_spread: 10 })), "Below min");
  assert.deepEqual(putsOf(stat("defense"), 7, get({ defense: 5 })), [{ key: "defense", value: 7 }]);
  // In the rows: +50 % of the lowest attack is above the highest of each of these, so each stays as it is.
  const up = of("attack", [50, 50, 50, 50, 50]);
  assert.deepEqual(up.map((s) => s.reason), ["Above max", "Above max", "Above max", "Invalid"]);
  const down = of("attack", [-50, -50, -50, -50, -50]);
  const sword = down.find((s) => s.name === "Long Sword")!;
  assert.equal(sword.proposed, 10);
  assert.deepEqual(sword.puts, [{ key: "attack", value: 10 }, { key: "attack_spread", value: 14 }], "20 to 24 becomes 10 to 24");
  const most = of("attack_most", [50, 50, 50, 50, 50]);
  assert.deepEqual(most.find((s) => s.name === "Long Sword")!.puts, [{ key: "attack_spread", value: 16 }], "the highest 24 becomes 36 over a lowest of 20");
  const least = of("attack_most", [-50, -50, -50, -50, -50]);
  assert.equal(least.find((s) => s.name === "Long Sword")!.reason, "Below min");
});

test("a result that does not fit its field, a column that cannot be edited and a table that cannot be edited leave the row as it is", () => {
  assert.ok(fits("ubyte", 255) && !fits("ubyte", 256) && !fits("ushort", -1) && fits("short", -1));
  assert.ok(fits("ulong", 5) && !fits("ulong", -1) && fits("long", -1) && !fits("long", 2 ** 60) && !fits("uint", 1.5));
  const slots = of("slots", [50, 50, 50, 50, 50]);
  assert.equal(slots.find((s) => s.name === "Gladius")!.reason, "Limit", "200 and a half more is more than a byte holds");
  assert.equal(slots.find((s) => s.name === "Bastard Sword")!.proposed, 3);
  const locked = COLS.map((c) => (c.key === "defense" ? { ...c, editable: false } : c));
  assert.ok(of("defense", [10, 10, 10, 10, 10], NONE, true, locked).filter((s) => s.level !== null).every((s) => s.reason === "Read only"));
  const shut = of("record4c", [10, 10, 10, 10, 10], NONE, false);
  // A table that cannot be edited is tried on all the same: each row says what it would get, and none is written.
  assert.ok(shut.every((s) => s.reason === "Read only" && !s.chosen && s.puts.length === 0));
  assert.equal(shut.find((s) => s.name === "Bastard Sword")!.proposed, 4070);
  assert.equal(changing(shut).length, 0);
  assert.deepEqual(partsOf(["items"], shut), []);
});

test("a row cleared by hand stays out when another curve lifts what held it, and a value is rounded as a whole number", () => {
  // Under +50 % the Gladius is held ("Limit"). "Clear selection" takes every row out, the held one as well.
  const high = of("slots", [50, 50, 50, 50, 50]);
  assert.equal(high.find((s) => s.name === "Gladius")!.reason, "Limit");
  assert.ok(anyFree(high) && !someOut(high, NONE));
  const cleared = allOut(high);
  assert.ok(cleared.has(3), "the row a reason holds is out too");
  // A lower curve lifts the reason: the row is free, and still out. One row pressed back in is the only one written.
  const back = new Set(cleared);
  back.delete(1);
  const low = of("slots", [-50, -50, -50, -50, -50], back);
  const gladius = low.find((s) => s.name === "Gladius")!;
  assert.equal(gladius.reason, "");
  assert.equal(gladius.chosen, false);
  assert.ok(someOut(low, back));
  assert.deepEqual(changing(low).map((s) => s.name), ["Bastard Sword"]);
  // 50 at +13 % is 56.5: up to 57 (50 × 1.13 is a hair under it in floating point).
  const one = [row(0, "Coin", [1, 5, 0, 0, 0, 50, 0])];
  const flat13: Points = [13, 13, 13, 13, 13];
  assert.equal(samplesOf(one, COLS, stat("record4c"), "required_level", flat13, spanOf([5]), NONE, true)[0]!.proposed, 57);
  // Between two points the percent is a fraction: 150 a third of the way from -50 % to -37 % is 81.5 exactly, up to
  // 82 (the fraction times 150 falls short of it), and 450 is 244.5, up to 245.
  const bent: Points = [0, -50, -37, 0, 0];
  const wide = { lo: 0, hi: 12 };
  assert.equal(proposedAt(bent, wide, 4, 150), 82);
  assert.equal(proposedAt(bent, wide, 4, 450), 245);
  // On a point, beyond the ends and with a flat curve it is the point's percent.
  assert.equal(proposedAt(bent, wide, 3, 200), 100);
  assert.equal(proposedAt(bent, wide, 99, 200), 200);
  assert.equal(proposedAt(bent, wide, -5, 200), 200);
  assert.equal(proposedAt(flat13, spanOf([5]), 5, 50), 57);
  // The selected row is listed even where the client has no name for it.
  const span = spanOf(levelsOf(ROWS, COLS, stat("record4c"), "required_level", 2));
  assert.ok(samplesOf(ROWS, COLS, stat("record4c"), "required_level", FLAT, span, NONE, true, 2).some((s) => s.index === 2));
  assert.ok(!of("record4c", FLAT).some((s) => s.index === 2));
  // A point that does not move is the same curve.
  const curve: Points = [0, 5, 0, 0, 0];
  assert.equal(pointPut(curve, 1, 5.2), curve);
  assert.equal(pointPut(curve, 1, Number.NaN), curve);
  assert.notEqual(pointPut(curve, 1, 6), curve);
});

test("the change is every row that changes, each with its columns, and nothing of a row that stays", () => {
  const late = of("record4c", [0, 0, 10, 0, 50], new Set([3]));
  assert.deepEqual(partsOf(["items"], late), [{ kind: "set", row: ["items", 1], edits: [{ path: ["record4c"], text: "4070" }] }]);
  assert.deepEqual(partsOf(["items"], of("record4c", FLAT)), []);
  const down = of("attack", [-50, -50, -50, -50, -50]);
  assert.deepEqual(partsOf(["items"], down)[0], { kind: "set", row: ["items", 0], edits: [{ path: ["attack"], text: "10" }, { path: ["attack_spread"], text: "14" }] });
});

test("the Values chart has a round top, and a long preview draws only the rows in sight", () => {
  assert.equal(topOf(of("record4c", FLAT)), 4000);
  assert.equal(topOf([]), 4);
  assert.deepEqual(windowOf(5000, 0, 330, 33), { from: 0, to: 18 });
  assert.deepEqual(windowOf(5000, 3300, 330, 33), { from: 92, to: 118 });
  assert.deepEqual(windowOf(3, 0, 330, 33), { from: 0, to: 3 });
});

test("the window reads the rows whole at one state of the table and writes them as one change, through the table's own way", () => {
  const src = read("src/features/record/BalanceAdjust.tsx");
  assert.match(src, /if \(next\.tableRevision !== first\.tableRevision\) throw/, "rows of two states of the table are never mixed");
  assert.match(src, /p\.run\(async \(\) => \(await editRows\(info\.tableId, parts, now\.revision\)\)\.state, said\)/, "one call, with the state the rows were read at");
  assert.equal(src.match(/editRows\(/g)?.length, 1);
  assert.doesNotMatch(src, /api\.table(Set|SetFields|Batch|Paste)\b/, "no other write");
  assert.match(src, /if \(making\.current \|\| !now \|\| !fresh \|\| !stat \|\| count === 0\) return;\s+making\.current = true;/, "a second press while the first is written does nothing, nor one on rows of an older state");
  assert.match(src, /const fresh = read\?\.key === key;/);
  assert.match(src, /was\.home === home && was\.shape !== got\.shape\) \{\s+if \(skipped\.current\.size\) \(setSkip\(new Set\(\)\), setMoved\(true\)\);/, "rows taken out by their place are let go, and said, once the table's rows moved, whichever rows were asked for then");
  assert.match(src, /now && stat && failed && !busy\s+\? <span role="alert"[^\n]+Read again<\/button>/, "a read that fails while older rows are in sight is said, with the way to ask again");
  assert.match(src, /const now = read\?\.home === home \? read : null;/, "the controls stay while other rows of the table are read: the keyboard is not dropped");
  assert.match(src, /setSkip\(out \? new Set\(\) : allOut\(samples\)\)/, "Clear selection takes every row out, the held ones too");
  assert.match(src, /const close = \(\) => void \(making\.current \|\| p\.onClose\(\)\);/, "it does not close under a change being written");
  assert.match(src, /if \(ok\) p\.onClose\(\);\s+else setAgain/, "a refusal keeps the window and reads the rows again");
  assert.match(src, /useFocusTrap\(box, close\);/);
  assert.match(src, /role="slider"[^>]*aria-valuemin=\{-MOST\} aria-valuemax=\{MOST\} aria-valuenow=\{v\}/);
  // The backend's command takes the parts as one undo step or none (session/rows_edit.rs), and refuses a table that moved.
  const rust = read("src-tauri/src/commands/map_rows.rs");
  assert.match(rust, /shown_at\(doc, seen\)\?;\s+let added = doc\.session\.edit_rows\(&parts\)\?;/);
  // Reached from the Balance tab and from the command list.
  assert.match(read("src/features/record/Balance.tsx"), /data-balance-adjust[^>]*onClick=\{p\.onAdjust\}/);
  assert.match(read("src/features/record/StageStrip.tsx"), /standAdjust\(info\.tableId, \(\) => setAdjusting\(true\)\)/);
  assert.match(read("src/features/commands.ts"), /"record\.adjust": \(\) => \{[^}]*askAdjust\(tableId\)/);
  assert.match(read("src/features/commandRules.ts"), /id: "record\.adjust", label: "Balance by level/);
});
