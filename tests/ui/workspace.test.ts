// The world editor's workspace (features/workspace): where panels are, the docks' sizes and the layouts kept by name
// are rules that are run; so are the command search and the order of the map's menus.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MOST_NAME, MOST_SAVED, SIZES, cleanName, firstLayout, forgotten, keptOf, layoutOf, moved, panelsAt, placeOf, resized, savedAs, shownAt, tabShown, type PanelDef } from "../../src/features/workspace/layout.ts";
import { commandsOf, found, type Menu } from "../../src/features/workspace/commands.ts";
import { mapMenus, type MapActs } from "../../src/features/servermap/workspaceMenus.ts";

const PANELS: PanelDef[] = [
  { id: "outliner", name: "World Outliner", home: "left" },
  { id: "details", name: "Details", home: "right" },
  { id: "content", name: "Content Browser", home: "bottom" },
  { id: "history", name: "History", home: "bottom" },
];

test("a panel is at its home until it is moved, and a dock shows the one moved into it", () => {
  const first = firstLayout();
  assert.equal(placeOf(first, PANELS[3]!), "bottom");
  assert.equal(shownAt(first, PANELS, "bottom")?.id, "content");
  const l = moved(first, "history", "right");
  assert.deepEqual(panelsAt(l, PANELS, "right").map((p) => p.id), ["details", "history"]);
  assert.equal(shownAt(l, PANELS, "right")?.id, "history");
  assert.equal(shownAt(tabShown(l, "right", "details"), PANELS, "right")?.id, "details");
  assert.deepEqual(first.at, {}, "the layout moved from is not changed");
});

test("a floating or closed panel leaves its dock, and an emptied dock shows nothing", () => {
  const l = moved(moved(firstLayout(), "details", "float"), "outliner", "closed");
  assert.equal(shownAt(l, PANELS, "right"), null);
  assert.equal(shownAt(l, PANELS, "left"), null);
  assert.deepEqual(panelsAt(l, PANELS, "float").map((p) => p.id), ["details"]);
  // The tab a dock remembered is not shown once its panel has left: the dock's first is.
  assert.equal(shownAt(moved(tabShown(firstLayout(), "bottom", "history"), "history", "float"), PANELS, "bottom")?.id, "content");
});

test("a dock's size stays between its least and its most, whatever is asked", () => {
  for (const side of ["left", "right", "bottom"] as const) {
    const [least, start, most] = SIZES[side];
    assert.equal(resized(firstLayout(), side, -50).size[side], least);
    assert.equal(resized(firstLayout(), side, 1e9).size[side], most);
    assert.equal(resized(firstLayout(), side, Number.NaN).size[side], start);
    assert.equal(resized(firstLayout(), side, least + 10.4).size[side], least + 10);
  }
});

test("a layout read from the store keeps only what is a layout's", () => {
  for (const junk of [null, 7, "x", [], { at: 5, size: "big", tab: [] }]) assert.deepEqual(layoutOf(junk), firstLayout());
  const l = layoutOf({ at: { details: "float", history: "nowhere" }, size: { left: 99999, right: "wide", bottom: 300 }, tab: { left: "outliner", right: 4 } });
  assert.deepEqual(l.at, { details: "float" });
  assert.deepEqual(l.size, { left: SIZES.left[2], right: SIZES.right[1], bottom: 300 });
  assert.deepEqual(l.tab, { left: "outliner" });
});

test("layouts are saved by a cleaned name, replaced under the same one, and no more than are kept", () => {
  assert.equal(cleanName("  Wide \n  outliner  "), "Wide outliner");
  assert.equal(cleanName("x".repeat(90)).length, MOST_NAME);
  let k = keptOf(null);
  assert.equal(savedAs(k, "   "), null);
  for (let i = 0; i < MOST_SAVED; i++) k = savedAs(k, `Layout ${i}`)!;
  assert.equal(Object.keys(k.saved).length, MOST_SAVED);
  assert.equal(savedAs(k, "One more"), null, "no more are kept");
  const over = savedAs({ ...k, now: moved(k.now, "details", "float") }, "Layout 3");
  assert.equal(over?.saved["Layout 3"]?.at.details, "float", "the same name is saved over");
  assert.equal("Layout 3" in forgotten(k, "Layout 3").saved, false);
});

test("what is kept survives the store and text that is no layout", () => {
  const k = savedAs({ now: resized(moved(firstLayout(), "history", "right"), "left", 336), saved: {} }, "Wide outliner")!;
  assert.deepEqual(keptOf(JSON.stringify(k)), k);
  for (const text of [null, "", "{", "[1,2]", '{"now":3,"saved":{"  bad name ":{}}}']) assert.deepEqual(keptOf(text), { now: firstLayout(), saved: {} });
});

const run = () => {};
const MENUS: Menu[] = [
  { name: "Edit", items: [{ id: "edit:undo", name: "Undo", run }, null, { id: "edit:snap", name: "Snap", run }] },
  { name: "Tools", items: [{ id: "tools:terrain", name: "Terrain", run }, { id: "tools:walls", name: "Walls", run }] },
];

test("the command search finds by every word typed, in the menu's name too", () => {
  const all = commandsOf(MENUS);
  assert.equal(all.length, 4, "the lines between groups are no commands");
  assert.deepEqual(found(all, "").map((c) => c.id), all.map((c) => c.id));
  assert.deepEqual(found(all, "WALL").map((c) => c.id), ["tools:walls"]);
  assert.deepEqual(found(all, "tools ter").map((c) => c.id), ["tools:terrain"]);
  assert.deepEqual(found(all, "edit walls"), []);
});

test("the map's menus are the eight of the workspace, in order, each item one of the page's actions", () => {
  const act = (name: string) => ({ name, run });
  const acts: MapActs = { file: [act("Save")], edit: [act("Undo"), null, false && act("Never"), act("Redo")], view: [act("From above")], camera: [act("Top view")], layers: [act("Buildings")], tools: [act("Select")], windows: [act("Terrain")], world: [], build: [act("Check the map for problems")], window: [{ id: "panel:details", name: "Details", run }], help: [act("Keys of the 3D map")] };
  const menus = mapMenus(acts);
  assert.deepEqual(menus.map((m) => m.name), ["File", "Edit", "View", "Tools", "World", "Build", "Window", "Help"]);
  const names = (n: number) => menus[n]!.items.map((c) => c?.name ?? "—");
  assert.deepEqual(names(1), ["Undo", "Redo"], "an action left out leaves no gap");
  assert.deepEqual(names(2), ["From above", "—", "Top view", "—", "Buildings"], "a line parts the groups of one menu");
  assert.deepEqual(names(4), [], "a menu with nothing for this map is empty, not made up");
  const ids = menus.flatMap((m) => m.items).filter((c) => c !== null).map((c) => c.id);
  assert.equal(new Set(ids).size, ids.length, "every command has its own id");
});

test("the map's keys: nothing under a dialog, and Undo is one step of one half", () => {
  const page = readFileSync(new URL("../../src/features/servermap/MapPage.tsx", import.meta.url), "utf8");
  const onKey = page.slice(page.indexOf("const onKey = "), page.indexOf("// ---- history, versions"));
  // A dialog over the page has the keys before any tool does.
  assert.ok(onKey.indexOf("if (modalOpen()) return;") > 0 && onKey.indexOf("if (modalOpen()) return;") < onKey.indexOf("t.onKey(x)"));
  // Undo and Redo stop at the map: the table editor's listener on the window would step the server map as well.
  const undo = onKey.slice(onKey.indexOf('matches(x, "undo")'), onKey.indexOf("t.onKey(x)"));
  assert.match(undo, /x\.stopPropagation\(\);/);
  assert.match(undo, /step\(verb, verb === "Undo" \? undoHalf : redoHalf\)\(\)/);
  const old = readFileSync(new URL("../../src/features/legacy/useMove3D.ts", import.meta.url), "utf8");
  assert.match(old, /matches\(x, "undo"\)\) return \(x\.preventDefault\(\), x\.stopPropagation\(\), undo\(\), true\)/);
  assert.match(old, /const onKeyDown = [^\n]*\n\s*if \(modalOpen\(\)\) return;/);
});
