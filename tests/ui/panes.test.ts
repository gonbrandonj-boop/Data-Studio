// Two areas side by side: which tab each shows, which one keys and commands go to (one, always), what moving a tab
// across or closing one leaves, the divider, and the layout kept between runs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MAX_SPLIT, MIN_AREA, MIN_SPLIT, areaOf, fitsTwo, behindAfter, canGoBeside, fromKept, moved, pruned, resized, shownIn, takesKeys, toKeep, type Layout } from "../../src/components/panes.ts";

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
  assert.match(readFileSync("src/App.tsx", "utf8"), /shownIn\(tabs, activeTab, layout, alone\)/);
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /shownIn\(tabs, activeTab, layout, alone\)/);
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
  assert.match(store, /if \(to === 1 && get\(\)\.narrow\) return "The window is too narrow for two tabs side by side: make it wider first";/);
  assert.match(read("src/App.tsx"), /setRoom\(whole\.getBoundingClientRect\(\)\.width\)/);
  assert.match(store, /const narrow = !fitsTwo\(width\), roomy = fitsDrawer\(width, 2\);/);
  assert.match(read("src/styles/studio.css"), /\.studio-area-shared \{\s+overflow: hidden;\s+\}/, "an area draws nothing over the other one");
  assert.match(read("src/styles/studio.css"), /\.studio-area-shared \[data-tight\] \{\s+flex-wrap: wrap;/, "a tool that does not fit goes to a second line");
  assert.match(read("src/App.tsx"), /\(two \|\| beside\) && "studio-area-shared"/, "beside the drawer too");
  assert.match(read("src/App.tsx"), /const drawer = wanted && \(!two \|\| roomy\);/, "the drawer's room goes to the two areas unless the window holds all three");
});
