// One to four areas, and the layouts laid over them: which tab each area shows, where each stands in the window,
// what moving, closing and arranging leave, the two dividers, the presets, and the named layouts kept between runs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { AREA_NAMES, SHAPE_AREAS, areaOf, areasOn, arranged, canGoBeside, fromKept, lastAfter, moved, placed, pruned, shownAll, shownIn, toKeep, type Layout } from "../../src/components/panes.ts";
import { MOST_LAYOUTS, MOST_NAME, PRESETS, SHAPES, layoutsFromKept, layoutsToKeep, nameWhy, shapeOf, tidyName, withLayout, withoutLayout, type NamedLayout } from "../../src/components/layouts.ts";

const tab = (key: string, kind = "table") => ({ key, kind });
const TABS = [tab("dashboard", "dashboard"), tab("table:1"), tab("table:2"), tab("table:3"), tab("table:4"), tab("asset:1:7", "asset")];
const one: Layout = { side: [], behind: null, split: 0.5 };
const movable = (t: { key: string; kind: string }) => canGoBeside(t, false);
const read = (path: string) => readFileSync(path, "utf8");

test("a window of one or two areas is exactly what it was", () => {
  assert.deepEqual(shownAll(TABS, "table:1", one), ["table:1", null, null, null]);
  const two: Layout = { side: ["table:2"], behind: "table:1", split: 0.5 };
  assert.deepEqual(shownAll(TABS, "table:2", two), ["table:1", "table:2", null, null]);
  assert.deepEqual(shownIn(TABS, "table:2", two), ["table:1", "table:2"], "the first two, as two areas are asked");
  const beside = moved(TABS, "table:2", one, "table:2", 1);
  assert.deepEqual(Object.keys(beside.layout).sort(), ["behind", "side", "split"], "nothing of the further areas is in the object until one is used");
});

test("each area keeps its own tab on screen: the one in front, the one left behind, or its newest", () => {
  const three: Layout = { side: ["table:2"], third: ["table:3", "table:4"], behind: "table:2", split: 0.5, last: ["table:1", "table:4", "table:2", "table:3"] };
  assert.equal(areaOf(three, "table:3"), 2);
  assert.equal(areaOf(three, "dashboard"), 0);
  assert.deepEqual(shownAll(TABS, "table:1", three), ["table:1", "table:2", "table:4", null], "the third area shows the newer of its two");
  assert.deepEqual(shownAll(TABS, "table:3", three), ["table:1", "table:2", "table:3", null], "chosen, a tab is shown in its own area and the others keep theirs");
  assert.equal(areasOn(shownAll(TABS, "table:1", three)), 3);
  // With nothing remembered, an area shows its last tab.
  assert.deepEqual(shownAll(TABS, "table:1", { ...three, last: undefined, behind: null }), ["table:1", "table:2", "table:4", null]);
  // A map in front has the window; the areas' tabs stay where they are.
  assert.deepEqual(shownAll(TABS, "table:1", three, (k) => k === "table:1"), ["table:1", null, null, null]);
});

test("the tab in front and what was in front are remembered newest first, and no further than the list holds", () => {
  const l: Layout = { ...one, last: ["a", "b", "c"] };
  assert.deepEqual(lastAfter(l, "c", "x"), ["x", "c", "a", "b"]);
  assert.deepEqual(lastAfter(one, "a", "b"), ["b", "a"]);
  const long: Layout = { ...one, last: Array.from({ length: 40 }, (_, i) => `t${i}`) };
  assert.equal(lastAfter(long, "a", "b").length, 24);
  assert.match(read("src/stores/app.ts"), /if \(s\.activeTab !== was\.activeTab && \(layout\.third \|\| layout\.last\)\) layout = \{ \.\.\.layout, last: lastAfter\(layout, was\.activeTab, s\.activeTab\) \};/);
});

test("a tab goes to a third and a fourth area, and no area changes its tab because another one was made", () => {
  const two = moved(TABS, "table:2", one, "table:2", 1);
  assert.deepEqual(shownAll(TABS, two.activeTab, two.layout), ["table:1", "table:2", null, null]);
  const three = moved(TABS, two.activeTab, two.layout, "table:4", 2);
  assert.deepEqual(three.layout.third, ["table:4"]);
  assert.equal(three.activeTab, "table:4");
  assert.deepEqual(shownAll(TABS, three.activeTab, three.layout), ["table:1", "table:2", "table:4", null], "the first two areas show what they showed");
  const four = moved(TABS, three.activeTab, three.layout, "asset:1:7", 3);
  assert.deepEqual(four.layout.fourth, ["asset:1:7"]);
  assert.deepEqual(shownAll(TABS, four.activeTab, four.layout), ["table:1", "table:2", "table:4", "asset:1:7"]);
  // The tab on screen in an area leaves it: that area shows the tab that stood before it in the strip, the others
  // what they showed.
  const left = moved(TABS, four.activeTab, four.layout, "table:1", 1);
  assert.deepEqual(shownAll(TABS, left.activeTab, left.layout), ["dashboard", "table:1", "table:4", "asset:1:7"]);
  // A tab that was not on screen leaves its area: that area keeps what it showed.
  const quiet = moved(TABS, four.activeTab, four.layout, "table:3", 1);
  assert.deepEqual(shownAll(TABS, quiet.activeTab, quiet.layout), ["table:1", "table:3", "table:4", "asset:1:7"]);
  // An area that is not in use yet is the next free one, whatever number was asked.
  const far = moved(TABS, "table:1", one, "table:3", 3);
  assert.deepEqual(far.layout.side, ["table:3"]);
  assert.equal(far.layout.third, undefined);
});

test("an area left empty gives its number to the next, so the areas in use are always the first ones", () => {
  const four: Layout = { side: ["table:2"], third: ["table:3"], fourth: ["table:4"], behind: null, split: 0.5 };
  const back = moved(TABS, "table:4", four, "table:2", 0);
  assert.deepEqual([back.layout.side, back.layout.third, back.layout.fourth], [["table:3"], ["table:4"], undefined]);
  const closed = pruned(TABS.filter((t) => t.key !== "table:3"), four);
  assert.deepEqual([closed.side, closed.third, closed.fourth], [["table:2"], ["table:4"], undefined]);
  assert.equal(pruned(TABS, four), four, "nothing gone: the same object");
  const kept = pruned(TABS.filter((t) => t.key !== "table:4"), { ...four, last: ["table:4", "table:2"] });
  assert.deepEqual(kept.last, ["table:2"], "a closed tab is forgotten");
  assert.equal(kept.fourth, undefined);
});

test("one area has the workspace, two stand side by side or one above the other, three and four make a grid", () => {
  const at = (shown: (string | null)[], stack = false) => placed(shown, stack);
  assert.deepEqual(at(["a", null, null, null]), { parts: [{ area: 0, key: "a", column: "1 / -1", row: "1 / -1" }], across: false, down: false, downColumn: "1 / -1" });
  const columns = at(["a", "b", null, null]);
  assert.deepEqual(columns.parts.map((p) => [p.column, p.row]), [["1", "1 / -1"], ["3", "1 / -1"]]);
  assert.deepEqual([columns.across, columns.down], [true, false]);
  const rows = at(["a", "b", null, null], true);
  assert.deepEqual(rows.parts.map((p) => [p.column, p.row]), [["1 / -1", "1"], ["1 / -1", "3"]]);
  assert.deepEqual([rows.across, rows.down], [false, true]);
  const three = at(["a", "b", "c", null], true);
  assert.deepEqual(three.parts.map((p) => [p.column, p.row]), [["1", "1 / -1"], ["3", "1"], ["3", "3"]], "the first is tall at the left; stacking is of two areas only");
  assert.equal(three.downColumn, "3", "the row divider crosses the right column only");
  const four = at(["a", "b", "c", "d"]);
  assert.deepEqual(four.parts.map((p) => [p.column, p.row]), [["1", "1"], ["3", "1"], ["1", "3"], ["3", "3"]]);
  assert.equal(four.downColumn, "1 / -1");
  // An area with nothing to show takes no place: the others close up.
  assert.deepEqual(at(["a", null, "c", null]).parts.map((p) => [p.area, p.column]), [[0, "1"], [2, "3"]]);
  const app = read("src/App.tsx");
  assert.match(app, /const grid = placed\(shown, !!layout\.stack\);/);
  assert.match(app, /\{grid\.across && <Divider box=\{box\} \/>\}\s+\{grid\.down && <Divider box=\{box\} down column=\{grid\.downColumn\} \/>\}/);
  assert.match(app, /aria-orientation=\{down \? "horizontal" : "vertical"\}/, "each divider says which way it lies");
  assert.match(app, /const digit = \["Digit1", "Digit2", "Digit3", "Digit4"\]\.indexOf\(e\.code\);/, "Ctrl+1 to Ctrl+4 give an area the focus");
});

test("the open tabs are arranged in one to four areas, the tab in front staying in the first", () => {
  const four = arranged(TABS, "table:1", one, "four", movable);
  assert.equal(four.short, 0);
  assert.deepEqual([four.layout.side, four.layout.third, four.layout.fourth], [["table:2"], ["table:3"], ["table:4"]], "in the strip's order");
  assert.deepEqual(shownAll(TABS, "table:1", four.layout), ["table:1", "table:2", "table:3", "table:4"]);
  // What is on screen now is taken first: an arrangement does not swap a document being looked at for another.
  const seen: Layout = { side: ["asset:1:7"], behind: "asset:1:7", split: 0.4 };
  const three = arranged(TABS, "table:1", seen, "three", movable);
  assert.deepEqual([three.layout.side, three.layout.third], [["table:2"], ["asset:1:7"]]);
  assert.equal(three.layout.split, 0.4, "the dividers stay where they are");
  const rows = arranged(TABS, "table:2", one, "rows", movable);
  assert.equal(rows.layout.stack, true);
  assert.deepEqual(rows.layout.side, ["table:1"]);
  const columns = arranged(TABS, "table:2", rows.layout, "columns", movable);
  assert.equal(columns.layout.stack, undefined);
  // Home, a client's page and Settings never leave the first area; too few documents leave areas unfilled.
  const few = [tab("dashboard", "dashboard"), tab("archive:1", "archive"), tab("table:1"), tab("table:2")];
  const short = arranged(few, "table:1", one, "four", movable);
  assert.equal(short.short, 2);
  assert.deepEqual([short.layout.side, short.layout.third], [["table:2"], undefined]);
  const back = arranged(TABS, "table:3", four.layout, "one", movable);
  assert.deepEqual([back.layout.side, back.layout.third, back.layout.fourth, back.layout.behind], [[], undefined, undefined, null]);
  assert.deepEqual(SHAPE_AREAS, { one: 1, columns: 2, rows: 2, three: 3, four: 4 });
  assert.deepEqual(AREA_NAMES, ["first", "second", "third", "fourth"]);
});

test("a refused arrangement changes nothing, and one that cannot fill every area says how many it filled", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /if \(shape !== "one" && short === areas - 1\) return \{ why: "Nothing else is open that can stand in an area of its own: open another table, file or model first" \};/);
  assert.match(store, /arrange: \(shape\) => \{\s+const got = arrangedNow\(get\(\), shape\);\s+if \("why" in got\) return got\.why;\s+set\(\{ layout: got\.layout \}\);/);
  assert.match(store, /applyLayout: \(named\) => \{\s+const got = arrangedNow\(get\(\), named\.shape\);\s+if \("why" in got\) return got\.why;/, "a layout that cannot be laid leaves the dividers and Details alone too");
  assert.match(store, /note: short > 0 \? `\$\{areas - short\} of \$\{areas\} areas are filled/);
});

test("both dividers' places are kept between runs, and what an older studio kept still reads", () => {
  assert.deepEqual(JSON.parse(toKeep({ ...one, split: 0.37 })), { version: 1, split: 0.37 }, "the row divider only once it was moved");
  const kept = toKeep({ side: ["table:2"], third: ["table:3"], behind: null, split: 0.37, down: 0.6, stack: true, last: ["table:2"] });
  assert.deepEqual(JSON.parse(kept), { version: 1, split: 0.37, down: 0.6 }, "tabs are of one run");
  assert.deepEqual(fromKept(kept), { side: [], behind: null, split: 0.37, down: 0.6 });
  assert.deepEqual(fromKept('{"version":1,"split":0.37}'), { side: [], behind: null, split: 0.37 }, "an older studio's");
  assert.deepEqual(fromKept('{"version":1,"split":0.37,"down":9}'), { side: [], behind: null, split: 0.37 }, "a row divider out of range stands in the middle");
  assert.match(read("src/stores/app.ts"), /return \{ layout: \{ \.\.\.s\.layout, \[down \? "down" : "split"\]: at \} \};/);
});

test("the arrangement on screen is named by its areas", () => {
  assert.equal(shapeOf(one), "one");
  assert.equal(shapeOf({ ...one, side: ["a"] }), "columns");
  assert.equal(shapeOf({ ...one, side: ["a"], stack: true }), "rows");
  assert.equal(shapeOf({ ...one, side: ["a"], third: ["b"], stack: true }), "three");
  assert.equal(shapeOf({ ...one, side: ["a"], third: ["b"], fourth: ["c"] }), "four");
  assert.deepEqual(SHAPES.map((s) => s.shape), ["one", "columns", "rows", "three", "four"]);
});

test("the studio's own layouts are Edit, Review, Art, Database and Compare", () => {
  assert.deepEqual(PRESETS.map((p) => [p.name, p.shape, p.details]), [["Edit", "one", "properties"], ["Review", "one", "changes"], ["Art", "columns", "hidden"], ["Database", "rows", "hidden"], ["Compare", "columns", "hidden"]]);
  for (const p of PRESETS) assert.ok(p.split >= 0.25 && p.split <= 0.75 && p.down >= 0.25 && p.down <= 0.75 && p.says.length > 10, p.name);
  const rules = read("src/features/commandRules.ts");
  for (const p of PRESETS) assert.match(rules, new RegExp(`id: "layout\\.${p.name.toLowerCase()}", label: "Layout: ${p.name}"`), `${p.name} is a command, found in Find and in the Window menu`);
  assert.match(read("src/features/commands.ts"), /"view\.layouts": \(\) => askShell\("layouts"\),/);
});

test("a layout is kept under a name of its own", () => {
  const a: NamedLayout = { name: "Twin clients", shape: "four", split: 0.4, down: 0.6 };
  assert.equal(tidyName("  Twin   clients "), "Twin clients");
  assert.equal(nameWhy("  ", []), "Give the layout a name first");
  assert.match(nameWhy("x".repeat(MOST_NAME + 1), [])!, /at most 40 characters: this one has 41/);
  assert.match(nameWhy("compare", [])!, /Compare is a layout that comes with the studio/);
  assert.equal(nameWhy("Twin clients", [a]), null, "its own name again: it is replaced");
  const full = Array.from({ length: MOST_LAYOUTS }, (_, i) => ({ ...a, name: `L${i}` }));
  assert.match(nameWhy("One more", full)!, /24 layouts are kept already/);
  assert.equal(nameWhy("l3", full), null, "replacing one of them is not one more");
  const two = withLayout([a], { name: " Art  desk ", shape: "columns", split: 0.6, down: 0.5 });
  assert.deepEqual(two.map((l) => l.name), ["Twin clients", "Art desk"]);
  const replaced = withLayout(two, { name: "twin clients", shape: "rows", split: 0.5, down: 0.5 });
  assert.deepEqual(replaced.map((l) => [l.name, l.shape]), [["twin clients", "rows"], ["Art desk", "columns"]], "in its place");
  assert.deepEqual(withoutLayout(replaced, "Art desk").map((l) => l.name), ["twin clients"]);
});

test("the kept layouts are read back as far as they can be: a bad entry is left out and the others stay", () => {
  const a: NamedLayout = { name: "Twin clients", shape: "four", split: 0.4, down: 0.6, details: "hidden" };
  assert.deepEqual(layoutsFromKept(layoutsToKeep([a])), [a]);
  for (const bad of [null, "", "{", "[]", '{"version":2,"layouts":[]}', '{"version":1}', '{"version":1,"layouts":{}}']) assert.deepEqual(layoutsFromKept(bad), [], String(bad));
  const mixed = JSON.stringify({
    version: 1,
    layouts: [
      null,
      { name: "No shape" },
      { name: "", shape: "one" },
      { name: "Edit", shape: "one" },
      { name: "Odd", shape: "five" },
      { name: " Wide  left ", shape: "columns", split: 7, down: "x", details: "everything" },
      { name: "wide left", shape: "rows" },
      a,
    ],
  });
  assert.deepEqual(layoutsFromKept(mixed), [{ name: "Wide left", shape: "columns", split: 0.5, down: 0.5 }, a], "dividers out of range stand in the middle; a second of one name and a preset's name are left out");
  const many = JSON.stringify({ version: 1, layouts: Array.from({ length: 40 }, (_, i) => ({ name: `L${i}`, shape: "one" })) });
  assert.equal(layoutsFromKept(many).length, MOST_LAYOUTS);
});

test("Workspace layouts runs the studio's own commands and changes no document", () => {
  const dialog = read("src/components/LayoutsDialog.tsx");
  assert.match(dialog, /const COMMAND: Record<Shape, string> = \{ one: "view\.one", columns: "view\.columns", rows: "view\.rows", three: "view\.three", four: "view\.four" \};/);
  assert.match(dialog, /if \(command\.off\) return setNote\(\{ text: `\$\{label\}: \$\{command\.off\}`, warn: true \}\);/, "an arrangement that cannot be made says why, in the window");
  assert.match(dialog, /aria-pressed=\{shape === now\} aria-disabled=\{off !== null \|\| undefined\} title=\{off \?\? says\}/);
  assert.match(dialog, /if \(e\.key !== "Enter" \|\| e\.nativeEvent\.isComposing\) return;/, "a name being composed is not saved by its Enter");
  assert.doesNotMatch(dialog, /closeTab|openTable|openFile|saveAll|invoke\(/, "it opens, closes and saves nothing");
  assert.match(read("src/components/frame/TitleMenu.tsx"), /useShellAsked\("layouts", \(\) => setLayouts\(true\)\);/);
});
