// Two areas side by side: which tab each shows, which one keys and commands go to (one, always), what moving a tab
// across or closing one leaves, the divider, and the layout kept between runs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { leastWidth } from "../../src/features/table/quick.ts";
import { MAX_SPLIT, MIN_AREA, MIN_SPLIT, areaOf, fitsTwo, behindAfter, canGoBeside, fromKept, moved, pruned, resized, shownAll, shownIn, stood, takesKeys, toKeep, type Layout } from "../../src/components/panes.ts";

const tab = (key: string, kind = "table") => ({ key, kind });
const TABS = [tab("dashboard", "dashboard"), tab("archive:1", "archive"), tab("table:5"), tab("table:6"), tab("asset:1:7", "asset")];
const one: Layout = { side: [], behind: null, split: 0.5 };
const read = (path: string) => readFileSync(path, "utf8");

test("with one area the tab in front is the only one shown, as before", () => {
  assert.deepEqual(shownIn(TABS, "table:5", one), ["table:5", null]);
  assert.equal(areaOf(one, "table:5"), 0);
});

test("a key goes to one tab only: the one in the area that has the focus", () => {
  const two: Layout = { side: ["table:6"], behind: "table:5", split: 0.5 };
  // The second area has the focus: both tables are on screen.
  const shown = shownIn(TABS, "table:6", two);
  assert.deepEqual(shown, ["table:5", "table:6"]);
  const takers = shown.filter((key) => key !== null && takesKeys("table:6", key));
  assert.deepEqual(takers, ["table:6"], "Ctrl+S, Ctrl+Z or a typed key reaches one editor, never both");
  // The focus moves to the first area: the other tab stays where it is, and stops taking keys.
  const behind = behindAfter(TABS, two, "table:6", "table:5");
  assert.equal(behind, "table:6");
  const after = { ...two, behind };
  assert.deepEqual(shownIn(TABS, "table:5", after), ["table:5", "table:6"], "nothing moves or is drawn anew when the focus changes");
  assert.deepEqual(shownIn(TABS, "table:5", after).filter((key) => key !== null && takesKeys("table:5", key)), ["table:5"]);
});

test("the editors' own key listeners ask before they act", () => {
  // Each of these listens on the window, so with two on screen both would hear a key.
  for (const [file, guard] of [
    ["src/features/table/useSelection.ts", /const key = \(e: KeyboardEvent\) => front\(\) && handlers\.current\.onKeyDown\(e\);/],
    ["src/features/legacy/TextEditor.tsx", /if \(!front\(\)\) return;\s+if \(\(e\.ctrlKey \|\| e\.metaKey\) && !e\.shiftKey && e\.key\.toLowerCase\(\) === "s"\)/],
    ["src/features/TextureEditor.tsx", /const onKey = \(e: KeyboardEvent\) => \{\s+if \(!front\(\)\) return;/],
  ] as const)
    assert.match(read(file), guard, file);
  assert.match(read("src/App.tsx"), /<PaneTab\.Provider value=\{tab\.key\}>/, "each editor knows the tab it is drawn in");
});

test("a tab chosen in the same area takes the place of the one shown there; the other area keeps its tab", () => {
  const two: Layout = { side: ["table:6", "asset:1:7"], behind: "table:5", split: 0.5 };
  assert.equal(behindAfter(TABS, two, "table:6", "asset:1:7"), "table:5", "same area: what is behind stays");
  assert.deepEqual(shownIn(TABS, "asset:1:7", two), ["table:5", "asset:1:7"]);
});

test("what is behind falls back to a tab of that area when the one remembered is gone or moved", () => {
  const two: Layout = { side: ["table:6"], behind: "gone", split: 0.5 };
  assert.deepEqual(shownIn(TABS, "table:6", two), ["asset:1:7", "table:6"], "the last tab of the first area");
  assert.deepEqual(shownIn(TABS, "table:5", { ...two, behind: null }), ["table:5", "table:6"]);
});

test("a tab goes beside, and back, without closing; the last one back makes one area again", () => {
  const beside = moved(TABS, "table:6", one, "table:6", 1);
  assert.deepEqual(beside.layout.side, ["table:6"]);
  assert.equal(beside.activeTab, "table:6", "it keeps the focus where it went");
  assert.deepEqual(shownIn(TABS, beside.activeTab, beside.layout), ["table:5", "table:6"], "the first area shows the tab that stood before it");
  const back = moved(TABS, beside.activeTab, beside.layout, "table:6", 0);
  assert.deepEqual(back.layout.side, []);
  assert.deepEqual(shownIn(TABS, back.activeTab, back.layout), ["table:6", null]);
});

test("the last tab of the first area does not leave it, and Home, a client's page and Settings stay there", () => {
  const only = [tab("dashboard", "dashboard"), tab("table:5")];
  assert.equal(canGoBeside(only[0]!, false), false);
  assert.equal(canGoBeside(tab("archive:1", "archive"), false), false);
  assert.equal(canGoBeside(tab("settings", "settings"), false), false);
  assert.equal(canGoBeside(tab("table:5"), false), true);
  assert.equal(canGoBeside(tab("table:9"), true), false, "a map tab is shown alone");
  assert.equal(canGoBeside(tab("asset:1:7", "asset"), false), true);
  assert.equal(canGoBeside(tab("file:1", "legacyfile"), false), true);
});

test("closing tabs takes them out of the second area, and an empty one closes", () => {
  const two: Layout = { side: ["table:6", "asset:1:7"], behind: "table:5", split: 0.4 };
  const left = TABS.filter((t) => t.key !== "table:6");
  assert.deepEqual(pruned(left, two), { side: ["asset:1:7"], behind: "table:5", split: 0.4 });
  const none = TABS.filter((t) => t.key !== "table:6" && t.key !== "asset:1:7");
  assert.deepEqual(pruned(none, two), { side: [], behind: null, split: 0.4 });
  assert.equal(pruned(TABS, two), two, "nothing gone: the same object, so nothing is drawn again");
});

test("the divider moves by the pointer and by the keyboard, and stops before either area is too narrow to use", () => {
  assert.equal(resized(0.5, 0.1), 0.6);
  assert.equal(resized(0.5, 5), MAX_SPLIT);
  assert.equal(resized(0.5, -5), MIN_SPLIT);
  assert.equal(resized(Number.NaN, 0), 0.5, "a share that is no number is the middle");
  const app = read("src/App.tsx");
  assert.match(app, /role="separator"[\s\S]{0,400}aria-valuenow=/, "a separator the keyboard reaches, with its value");
  assert.match(app, /ArrowLeft[\s\S]{0,200}ArrowRight|ArrowRight[\s\S]{0,200}ArrowLeft/);
});

test("the layout kept between runs is read back only as far as it is valid", () => {
  const kept = toKeep({ side: ["table:6"], behind: "table:5", split: 0.37 });
  assert.deepEqual(JSON.parse(kept), { version: 1, split: 0.37 }, "tabs are of one run: only the divider's place is kept");
  assert.deepEqual(fromKept(kept), { side: [], behind: null, split: 0.37 });
  for (const bad of [null, "", "{", "[]", '{"version":2,"split":0.3}', '{"version":1,"split":"x"}', '{"version":1,"split":7}', '{"version":1}'])
    assert.deepEqual(fromKept(bad), one, String(bad));
});

test("a map tab is never on screen with another: in front it has the window, behind it another tab stands in", () => {
  const tabs = [...TABS, tab("table:9")];
  const map = (key: string) => key === "table:9";
  const two: Layout = { side: ["table:6"], behind: "table:6", split: 0.5 };
  assert.deepEqual(shownIn(tabs, "table:9", two, map), ["table:9", null], "the map in front: one area, as before there were two");
  assert.deepEqual(shownIn(tabs, "table:5", two, map), ["table:5", "table:6"], "the second area's tabs stayed where they were");
  // The map was in front, then a tab of the second area is chosen: the first area shows another tab, not the map.
  const after = { ...two, behind: behindAfter(tabs, two, "table:9", "table:6") };
  assert.equal(after.behind, "table:9");
  const shown = shownIn(tabs, "table:6", after, map);
  assert.equal(shown[1], "table:6");
  assert.notEqual(shown[0], "table:9");
  assert.equal(shown[0], "asset:1:7", "the first area's last tab that is no map");
  assert.match(readFileSync("src/App.tsx", "utf8"), /shownAll\(tabs, activeTab, layout, alone\)/);
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /shownAll\(tabs, activeTab, layout, alone\)/);
});

test("a window too narrow for two usable areas shows the tab in front alone, and nothing is moved", () => {
  assert.equal(fitsTwo(2 * MIN_AREA), true);
  assert.equal(fitsTwo(2 * MIN_AREA - 1), false);
  // The studio's smallest window (1100 wide, 228 of it the sidebar) is one area; 1480 holds two.
  assert.equal(fitsTwo(1100 - 228 - 8), false);
  assert.equal(fitsTwo(1480 - 228 - 8), true);
  const two: Layout = { side: ["table:6"], behind: "table:6", split: 0.5 };
  const everyTab = () => true;
  assert.deepEqual(shownIn(TABS, "table:5", two, everyTab), ["table:5", null]);
  assert.deepEqual(shownIn(TABS, "table:6", two, everyTab), ["table:6", null], "a tab of the second area too, with the window to itself");
  assert.deepEqual(shownIn(TABS, "table:5", two), ["table:5", "table:6"], "wider again: as it was");
  const store = read("src/stores/app.ts");
  assert.match(store, /return \(key: string\) => narrow \|\| maps\.has\(key\);/);
  assert.match(store, /if \(to >= 1 && get\(\)\.narrow\) return "The window is too narrow for two tabs side by side: make it wider first";/);
  assert.match(store, /if \(shape !== "one" && s\.narrow\) return \{ why: "The window is too narrow for two tabs side by side: make it wider first" \};/, "an arrangement of several areas too");
  assert.match(read("src/App.tsx"), /setRoom\(whole\.getBoundingClientRect\(\)\.width\)/);
  assert.match(store, /const narrow = !fitsTwo\(width\), roomy = fitsDrawer\(width, 2\);/);
  assert.match(read("src/styles/studio.css"), /\.studio-area-shared \{\s+overflow: hidden;\s+\}/, "an area draws nothing over the other one");
  assert.match(read("src/styles/studio.css"), /\.studio-area-shared \[data-tight\] \{\s+flex-wrap: wrap;/, "a tool that does not fit goes to a second line");
  assert.match(read("src/App.tsx"), /\(two \|\| beside\) && "studio-area-shared"/, "beside the drawer too");
  // Seen 2026-12-24 with four areas and a divider at its limit (an area 285 px wide): the quick filters were cut off.
  assert.match(read("src/styles/studio.css"), /\.studio-area-shared \[data-tight\] \.quick-bar \{\s+flex-wrap: wrap;/, "the quick filters go to a second line as well");
  assert.match(read("src/features/table/QuickBar.tsx"), /className="quick-bar flex min-w-\[min\(var\(--least\),100%\)\] flex-1 items-center gap-2 text-xs @max-\[859px\]:min-w-\[min\(var\(--least-narrow\),100%\)\]"/, "never wider than the area it is in");
  // Seen 2026-12-25 in one area at 1100 and 1024 with Armor chosen (three filters more): the filters lay over the
  // tools beside them and the view switch left the window. Their least width is counted as they are drawn, the search
  // box gives way first, and what still does not fit goes to a second line in any area.
  assert.deepEqual([leastWidth(1, 1, true, 0), leastWidth(1, 4, true, 0), leastWidth(0, 2, false, 1), leastWidth(0, 0, false, 0)], [356, 644, 256, 0]);
  assert.equal(leastWidth(1, 4, true, 0, true), 548, "where the strip of kinds is one drop-down it counts as one");
  assert.match(read("src/features/table/QuickBar.tsx"), /"--least": `\$\{leastWidth\(tabs\.length, filters\.length - tabs\.length, onGrades !== null, stray\.length\)\}px`, "--least-narrow": `\$\{leastWidth\(tabs\.length, filters\.length - tabs\.length, onGrades !== null, stray\.length, true\)\}px`/);
  assert.match(read("src/styles/studio.css"), /\n\[data-tight\]:has\(> \.quick-bar\) \{\s+flex-wrap: wrap;\s+height: auto;/);
  assert.match(read("src/features/table/Toolbar.tsx"), /p\.quick \? "max-w-\[200px\] min-w-\[130px\] flex-\[1_1_130px\]"/, "the search box gives way before a second line is taken");
  assert.match(read("src/features/table/Toolbar.tsx"), /<div data-tools-end className="ml-auto flex shrink-0 items-center gap-2 empty:hidden">\s+\{isList && <ViewsMenu/, "the tools at the right end go to the second line together, and stay at the right");
  assert.match(read("src/features/table/QuickBar.tsx"), /const MENU = "max-w-28 flex-\[1_1_88px\]";/, "a drop-down is counted at its least, so the filters are one line wherever they fit");
  assert.match(read("src/features/TableEditor.tsx"), /className=\{TIGHT\} onClick=\{\(\) => setDbOpen\(true\)\} title="Database: [^"]+"><span className=\{WORD\}>Database<\/span>/, "in a narrow window the word gives way, as Filter's does");
  assert.match(read("src/App.tsx"), /const drawer = wanted && \(!wide \|\| !two \|\| roomy\);/, "a drawer at a side gives its room to the two areas unless the window holds all three");
});

test("a workspace opened again as it stood: its areas, what each shows, the dividers", () => {
  const tabs = [tab("dashboard", "dashboard"), tab("archive:1", "archive"), tab("t1"), tab("t2"), tab("t3"), tab("t4"), tab("t5")];
  const to = (at: number, keys: string[], insert = false) => ({ at, insert, keys });
  // Two areas: the other one's tab by `behind`, as two areas always did, and one above the other when it was so.
  const two = stood(one, [to(1, ["t2", "t3"])], ["t1", "t2"], { split: 0.3, stack: true });
  assert.deepEqual(two, { side: ["t2", "t3"], behind: "t2", split: 0.3, stack: true });
  assert.deepEqual(shownAll(tabs, "t1", two), ["t1", "t2", null, null]);
  // Four: each area shows the tab it showed, whichever has the focus.
  const four = stood(one, [to(1, ["t2"]), to(2, ["t3"]), to(3, ["t4", "t5"])], ["t4", "t1", "t2", "t3"], { split: 0.35, down: 0.6, stack: false });
  assert.deepEqual(four, { side: ["t2"], behind: null, split: 0.35, down: 0.6, third: ["t3"], fourth: ["t4", "t5"], last: ["t4", "t1", "t2", "t3"] });
  assert.deepEqual(shownAll(tabs, "t4", four), ["t1", "t2", "t3", "t4"]);
  // Onto a window that has areas already: after the tabs there; a tab is in one area; a divider out of range is not taken.
  const onto = stood({ side: ["t5", "t2"], behind: "t5", split: 0.5 }, [to(1, ["t3"]), to(2, ["t2"])], ["t1"], { split: 4, down: 0.1 });
  assert.deepEqual(onto, { side: ["t5", "t3"], behind: null, split: 0.5, third: ["t2"], last: ["t1"] });
  // A new area at a number: the ones from there stand one further. One past the last is the next one.
  const between = stood({ side: ["t3"], behind: null, split: 0.5 }, [to(1, ["t2"], true), to(3, ["t4"], true)], ["t1"], {});
  assert.deepEqual([between.side, between.third, between.fourth], [["t2"], ["t3"], ["t4"]]);
  // More areas than the window holds share the last: no tab is left without one.
  const full: Layout = { side: ["t2"], behind: null, split: 0.5, third: ["t3"], fourth: ["t4"] };
  assert.deepEqual(stood(full, [to(1, ["t5"], true)], ["t1"], {}).fourth, ["t3", "t4"]);
  // A later try onto a window that has its areas says nothing of the dividers: one above the other stays so, and the
  // divider stays where the user has it.
  const stacked = stood({ side: ["t2"], behind: "t2", split: 0.3, stack: true }, [to(1, ["t3"])], ["t1", "t2"], {});
  assert.deepEqual([stacked.side, stacked.stack, stacked.split, stacked.behind], [["t2", "t3"], true, 0.3, "t2"]);
  // Nothing to put in another area leaves the layout's areas as they are.
  assert.deepEqual(stood(one, [], ["t1"], {}), { side: [], behind: null, split: 0.5 });
});
