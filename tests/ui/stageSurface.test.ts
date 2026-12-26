// The stage's surface menu (Direction D v31's "Spot17", viewport17.jsx:27-69, view.jsx:68-99): what it offers for a
// place of the model and for the view beside it, its keys, where it stands, and how the stage's tools take it up.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { entryOf, entryStep, isMenuKey, menuAt, menuSays, menuWide, MENU_WIDE, STILL, surfaceEntries } from "../../src/features/record/surfaceRules.ts";

const ids = (s: Parameters<typeof surfaceEntries>[0]) => surfaceEntries(s).map((l) => l.id);

test("on the model the menu starts the lens, the probe and the ruler there and leaves the part alone", () => {
  assert.deepEqual(ids({ hit: true, parts: 3, hidden: 0, views: true }), ["lens", "probe", "ruler", "isolate", "frame", "views"]);
  assert.deepEqual(surfaceEntries({ hit: true, parts: 3, hidden: 0, views: true }).map((l) => l.key ?? ""), ["Z", "P", "M", "I", "F", "B"]);
  assert.deepEqual(surfaceEntries({ hit: true, parts: 3, hidden: 0, views: true }).map((l) => l.name), ["Magnify here", "Inspect surface", "Measure from here", "Isolate part", "Frame model", "Camera bookmarks"]);
  // A model of one part has nothing to leave out, and a part that stands alone already is not left alone again.
  assert.deepEqual(ids({ hit: true, parts: 1, hidden: 0, views: true }), ["lens", "probe", "ruler", "frame", "views"]);
  assert.deepEqual(ids({ hit: true, parts: 3, hidden: 2, views: true }), ["lens", "probe", "ruler", "all", "frame", "views"]);
  assert.deepEqual(ids({ hit: true, parts: 3, hidden: 1, views: true }), ["lens", "probe", "ruler", "isolate", "all", "frame", "views"]);
});

test("beside the model it leads to the view's own lists, and a model without saved views has no bookmarks line", () => {
  assert.deepEqual(ids({ hit: false, parts: 3, hidden: 0, views: true }), ["sides", "light", "tools", "frame", "views"]);
  assert.deepEqual(ids({ hit: false, parts: 3, hidden: 1, views: false }), ["sides", "light", "tools", "all", "frame"]);
  const lines = surfaceEntries({ hit: false, parts: 1, hidden: 0, views: true });
  assert.equal(lines.find((l) => l.id === "frame")?.rule, true, "a line is drawn over Frame model");
  assert.equal(lines.filter((l) => l.rule).length, 1);
  assert.equal(menuSays("Blade.3DC"), "Blade.3DC actions");
  assert.equal(menuSays(null), "View actions");
});

test("the menu's keys: letters run a line, the arrows and Tab go round, Home and End go to the ends", () => {
  const lines = surfaceEntries({ hit: true, parts: 2, hidden: 0, views: true });
  assert.equal(entryOf(lines, "z")?.id, "lens");
  assert.equal(entryOf(lines, "I")?.id, "isolate", "I is Isolate part in the menu");
  assert.equal(entryOf(lines, "b")?.id, "views");
  assert.equal(entryOf(lines, "x"), null);
  assert.equal(entryOf(lines, "Enter"), null, "a named key is no letter");
  assert.equal(entryOf(surfaceEntries({ hit: false, parts: 2, hidden: 0, views: true }), "z"), null, "beside the model there is nothing to magnify");
  assert.equal(entryStep(0, 6, "ArrowDown", false), 1);
  assert.equal(entryStep(5, 6, "ArrowDown", false), 0);
  assert.equal(entryStep(0, 6, "ArrowUp", false), 5);
  assert.equal(entryStep(5, 6, "Tab", false), 0);
  assert.equal(entryStep(0, 6, "Tab", true), 5);
  assert.equal(entryStep(3, 6, "Home", false), 0);
  assert.equal(entryStep(3, 6, "End", false), 5);
  assert.equal(entryStep(3, 6, "a", false), null);
  assert.equal(entryStep(0, 0, "ArrowDown", false), null);
  // The keyboard's way to it.
  const key = (over: object) => ({ key: "F10", shiftKey: true, ctrlKey: false, metaKey: false, altKey: false, ...over });
  assert.equal(isMenuKey(key({})), true);
  assert.equal(isMenuKey(key({ shiftKey: false })), false, "F10 alone is the window's");
  assert.equal(isMenuKey(key({ key: "ContextMenu", shiftKey: false })), true);
  assert.equal(isMenuKey(key({ ctrlKey: true })), false);
  assert.equal(isMenuKey(key({ repeat: true })), false);
});

test("the menu stands right of the place and a little above, left of it without room, and inside the stage", () => {
  assert.equal(MENU_WIDE, 244);
  assert.equal(menuWide(900), 244);
  assert.equal(menuWide(200), 184, "a narrow stage: its width less 8 at each side");
  assert.deepEqual(menuAt(300, 200, 900, 600, 244, 230), { left: 317, top: 160 });
  assert.deepEqual(menuAt(800, 200, 900, 600, 244, 230), { left: 539, top: 160 }, "no room at the right: left of the place");
  assert.deepEqual(menuAt(300, 20, 900, 600, 244, 230), { left: 317, top: 8 }, "never over the top");
  assert.deepEqual(menuAt(300, 590, 900, 600, 244, 230), { left: 317, top: 362 }, "never under the bottom");
  assert.deepEqual(menuAt(100, 100, 200, 300, 184, 230), { left: 8, top: 60 }, "a narrow stage: at its left edge");
  assert.equal(STILL, 3, "a right press that moved further slid the picture");
});

test("the stage's tools take the menu up: asked by Shift and a right press, the menu key or the column; refused beside anything else", () => {
  const tools = readFileSync("src/features/record/StageTools.tsx", "utf8");
  assert.match(tools, /if \(!seen \|\| !box \|\| p\.clean \|\| open !== null \|\| mode !== null \|\| turntable \|\| surface\) return;/);
  assert.match(tools, /setSurface\(\{ x: to\.x - box\.left, y: to\.y - box\.top, hit: seen\.pick\(to\.x, to\.y\) \}\);/);
  assert.match(tools, /useSurfaceAsk\(here, askSurface\);/);
  assert.match(tools, /if \(isMenuKey\(e\)\) return void \(took\(\), askSurface\(null\)\);/);
  assert.match(tools, /\{ id: "surface", icon: MousePointerClick, name: "Surface actions",[^\n]*run: \(\) => \(surface \? shut\(false\) : askSurface\(null\)\) \}/, "the column's button closes the menu it opened");
  // A model turning by itself stands while the menu is open, and turns again when it closes.
  assert.match(tools, /spun\.current = p\.turning;\n\s*seen\.spin\(false\);/);
  assert.match(tools, /if \(spun\.current\) \(\(spun\.current = false\), view\(\)\?\.spin\(true\)\);/);
  // What the lines do: a tool is started at the place, the part is left alone, the view's lists open.
  assert.match(tools, /if \(id === "lens" \|\| id === "probe" \|\| id === "ruler"\) return void \(hit && use\(id, hit\)\);/);
  assert.match(tools, /if \(id === "isolate"\) return void \(hit && alone\(hit\.part\)\);/);
  assert.match(tools, /if \(id === "all"\) return void p\.setHidden\(new Set\(\)\);/);
  assert.match(tools, /if \(id === "frame"\) return void \(p\.fit\(\), setSide\("front"\)\);/);
  assert.match(tools, /toggle\(id === "sides" \? "view" : id === "light" \? "studio" : "views"\);/);
  assert.match(tools, /setSurface\(null\); \/\/ and so was the menu's place/, "another model: the menu's place was on the one before");
  assert.match(tools, /<Ruler look=\{p\.look\} press=\{p\.pressed\} close=\{\(\) => use\(null\)\} from=\{from\} \/>/);
  // The tools start with the place already taken.
  const probe = readFileSync("src/features/record/StageProbe.tsx", "utf8");
  assert.match(probe, /useState<StagePick\[\]>\(\(\) => \(from \? \[from\] : \[\]\)\);/);
  assert.match(probe, /useState<StagePick \| null>\(from \?\? null\);/);
  assert.match(probe, /useState<LensFactor>\(from \? LENS_FACTORS\[0\] : LENS_FIRST\);/);
  assert.match(probe, /if \(!from\) aimAt\(box\.left \+ box\.width \/ 2, box\.top \+ box\.height \/ 2\);/);
});

test("the menu itself: a right press without Shift is not its own, Escape gives the keyboard back, a press elsewhere closes it", () => {
  const menu = readFileSync("src/features/record/StageSurface.tsx", "utf8");
  assert.match(menu, /if \(began \? !began\.shift : document\.activeElement !== stage \|\| e\.target !== stage\) return;/);
  assert.match(menu, /else if \(Math\.hypot\(e\.clientX - began\.x, e\.clientY - began\.y\) <= STILL\) asked\.current\(\{ x: e\.clientX, y: e\.clientY \}\);/);
  assert.match(menu, /if \(e\.key === "Escape"\) return void \(took\(\), close\(true\)\);/);
  // A press on the column's own button is not "elsewhere": that button closes the menu itself.
  assert.match(menu, /const away = \(e: Event\) => void \(box\.current\?\.contains\(e\.target as Node\) \|\| \(e\.target as Element \| null\)\?\.closest\?\.\('\[data-stage-tool="surface"\]'\) \|\| closed\.current\(false\)\);/);
  assert.match(menu, /role="menu" aria-label=\{menuSays\(name\)\}/);
  assert.match(menu, /role="menuitem" tabIndex=\{-1\} data-surface-entry=\{l\.id\}/);
  // The first line has the keyboard, and only once the menu is seen: seen in the real window on 2026-12-25, a menu
  // still hidden for its measuring took no keyboard, and the stage's keys ran under it.
  assert.match(menu, /useLayoutEffect\(\(\) => void \(placed && box\.current\?\.querySelector<HTMLElement>\("\[role=menuitem\]"\)\?\.focus\(\{ preventScroll: true \}\)\), \[placed\]\);/);
  assert.match(readFileSync("src/features/record/StageTools.tsx", "utf8"), /if \(surface\) return void \(e\.key === "Escape" && \(took\(\), shut\(true\)\)\);/);
});
