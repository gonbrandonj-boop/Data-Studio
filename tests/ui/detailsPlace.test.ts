// Where Details stands (docs/REDESIGN.md C2): a side, under the areas, floating; folded to a strip; kept between runs.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { COMMANDS, menuOf } from "../../src/features/commandRules.ts";
import { boxByKey, boxIn, FIRST, FOLDED, HEAD, LEAST, movedBox, placingFromKept, placingToKeep, PLACES, sizedBox, STEP, takesWidth, type Placing } from "../../src/features/drawer/place.ts";

const read = (path: string) => readFileSync(path, "utf8");

test("only at a side and unfolded does Details take width from the areas", () => {
  assert.deepEqual(PLACES.map((place) => takesWidth({ place, folded: false })), [true, true, false, false]);
  for (const place of PLACES) assert.equal(takesWidth({ place, folded: true }), false, `${place}, folded`);
  assert.equal(FIRST.place, "right", "as the inspector stood, until it is moved");
});

test("a floating panel is always wholly inside the workspace, at a size it can be used at", () => {
  assert.deepEqual(boxIn({ x: 40, y: 30, w: 400, h: 300 }, 1200, 800), { x: 40, y: 30, w: 400, h: 300 }, "inside already: as it was");
  // Left on a screen that is gone, far to the right and below.
  assert.deepEqual(boxIn({ x: 4000, y: 2500, w: 400, h: 300 }, 1200, 800), { x: 800, y: 500, w: 400, h: 300 });
  assert.deepEqual(boxIn({ x: -900, y: -50, w: 400, h: 300 }, 1200, 800), { x: 0, y: 0, w: 400, h: 300 });
  // The window made smaller than the panel was: it shrinks to the workspace, never under its least size.
  assert.deepEqual(boxIn({ x: 100, y: 100, w: 900, h: 700 }, 600, 400), { x: 0, y: 0, w: 600, h: 400 });
  assert.deepEqual(boxIn({ x: 10, y: 10, w: 20, h: 20 }, 1200, 800), { x: 10, y: 10, ...LEAST });
  assert.deepEqual(boxIn({ x: 50, y: 50, w: 400, h: 300 }, 200, 100), { x: 0, y: 0, ...LEAST }, "a workspace under the least size: at its corner");
  assert.deepEqual(boxIn({ x: 10.4, y: 10.6, w: 400.2, h: 300.7 }, 1200, 800), { x: 10, y: 11, w: 400, h: 301 }, "whole pixels");
});

test("moving stops at the workspace's edges, and sizing keeps the corner where it is", () => {
  const box = { x: 100, y: 100, w: 400, h: 300 };
  assert.deepEqual(movedBox(box, 50, -20, 1200, 800), { x: 150, y: 80, w: 400, h: 300 });
  assert.deepEqual(movedBox(box, 5000, 5000, 1200, 800), { x: 800, y: 500, w: 400, h: 300 });
  assert.deepEqual(sizedBox(box, 100, 50, 1200, 800), { x: 100, y: 100, w: 500, h: 350 });
  assert.deepEqual(sizedBox(box, 5000, 5000, 1200, 800), { x: 100, y: 100, w: 1100, h: 700 }, "to the edge, not past it");
  assert.deepEqual(sizedBox(box, -5000, -5000, 1200, 800), { x: 100, y: 100, ...LEAST });
});

test("the arrow keys move a floating panel, with Shift they size it, and no other key does anything", () => {
  const box = { x: 100, y: 100, w: 480, h: 300 };
  assert.deepEqual(boxByKey(box, "ArrowRight", false, 1200, 800), { ...box, x: 100 + STEP });
  assert.deepEqual(boxByKey(box, "ArrowUp", false, 1200, 800), { ...box, y: 100 - STEP });
  assert.deepEqual(boxByKey(box, "ArrowDown", true, 1200, 800), { ...box, h: 300 + STEP });
  assert.deepEqual(boxByKey(box, "ArrowLeft", true, 1200, 800), { ...box, w: 480 - STEP });
  assert.deepEqual(boxByKey({ ...box, w: LEAST.w + 4 }, "ArrowLeft", true, 1200, 800), { ...box, w: LEAST.w }, "never narrower than its tabs need");
  assert.equal(boxByKey(box, "Enter", false, 1200, 800), null);
  assert.equal(boxByKey(box, "a", true, 1200, 800), null);
});

test("what is kept comes back, and a bad part loses only itself", () => {
  const chosen: Placing = { place: "float", folded: true, box: { x: 12, y: 34, w: 500, h: 420 } };
  assert.deepEqual(placingFromKept(placingToKeep(chosen)), chosen);
  for (const bad of [null, "", "{", "7", "[]", '{"v":2,"place":"left"}']) assert.deepEqual(placingFromKept(bad), FIRST, String(bad));
  assert.notEqual(placingFromKept(null).box, FIRST.box, "a box of its own: moving it never changes the first run's");
  // Partial data: each part by itself.
  assert.deepEqual(placingFromKept('{"v":1,"place":"below"}'), { ...FIRST, place: "below" });
  assert.deepEqual(placingFromKept('{"v":1,"place":"attic","folded":true,"box":{"x":1,"y":2,"w":330,"h":240}}'), { place: "right", folded: true, box: { x: 1, y: 2, w: 330, h: 240 } });
  assert.deepEqual(placingFromKept('{"v":1,"place":"left","folded":"yes","box":{"x":1,"y":2,"w":"wide","h":240}}'), { ...FIRST, place: "left" });
  assert.deepEqual(placingFromKept('{"v":1,"place":"float","box":{"x":1,"y":2,"w":0,"h":-4}}'), { ...FIRST, place: "float" }, "a box with no size is none");
});

test("each place is a command of the View menu, marked when Details stands there, and the panel's own menu lists the same five", () => {
  const ids = ["details.right", "details.left", "details.below", "details.float", "details.fold"];
  const view = menuOf("View", COMMANDS).map((m) => m.command.id as string);
  const at = view.indexOf("view.details");
  assert.ok(at >= 0 && ids.every((id) => view.includes(id)));
  assert.ok(ids.every((id) => view.indexOf(id) > at), "after Show or hide Details");
  for (const id of ids) assert.match(COMMANDS.find((c) => c.id === id)!.why({ details: false } as never)!, /Nothing in front has details/, id);
  const state = read("src/features/commandState.ts");
  for (const id of ids) assert.match(state, new RegExp(`const ON:[^]*?"${id.replace(".", "\\.")}":`), id);
  const run = read("src/features/commands.ts");
  assert.match(run, /s\.setPlacing\(\{ place, folded: false \}\);\s+s\.setDrawer\(\{ open: true \}\);/, "choosing a place shows the panel there, unfolded");
  const panel = read("src/features/drawer/Drawer.tsx");
  assert.match(panel, /const PLACE_COMMANDS = \["view\.details", "details\.right", "details\.left", "details\.below", "details\.float", "details\.fold"\] as const;/, "hiding it is the menu's first line");
  assert.match(panel, /<MenuList menu="View" only=\{PLACE_COMMANDS\}/, "the studio's own commands, not a second list");
});

test("the panel is laid out by its place, kept between runs, and Reset layout puts it back", () => {
  const app = read("src/App.tsx");
  assert.match(app, /const wide = useApp\(\(s\) => takesWidth\(s\.placing\)\);\s+const drawer = wanted && \(!wide \|\| !two \|\| roomy\);/, "two areas give way only to a panel that takes their width");
  assert.match(app, /const beside = drawer && !max && wide;/);
  assert.match(app, /drawer && place === "below" && "flex-col"/);
  const store = read("src/stores/app.ts");
  assert.match(store, /placing: placingFromKept\(keptPlacing\(\)\),/);
  assert.match(store, /localStorage\.setItem\(PLACING_KEY, placingToKeep\(s\.placing\)\);/);
  assert.match(store, /resetWorkspace: \(\) => set\(\{ [^}]*placing: placingFromKept\(null\) \}\),/);
  const panel = read("src/features/drawer/Drawer.tsx");
  assert.match(panel, /const box = floats && room \? boxIn\(held \?\? placing\.box, room\.w, room\.h, folded\) : null;/, "drawn inside the workspace as it is now");
  // Found in review 2026-12-24.
  assert.match(panel, /hold\.current = null;\s+setHeld\(null\);\s+const parent = floats \? host\.current\?\.parentElement : null;/, "a carry cut short by a new place leaves nothing behind");
  assert.match(panel, /if \(!\(e\.buttons & 1\)\) return released\(\);/, "no carry without the button down");
  assert.equal((panel.match(/onLostPointerCapture=\{released\}/g) ?? []).length, 2, "the handle and the corner");
  assert.match(panel, /if \(at && at !== document\.body\) return;\s+host\.current\?\.querySelector<HTMLElement>\(`\[data-tab="\$\{tab\}"\]`\)\?\.focus\(/, "folding never leaves the keyboard on nothing");
});

test("a folded floating panel is kept in view by what is drawn of it: its handle and head", () => {
  const box = { x: 100, y: 100, w: 400, h: 460 };
  assert.equal(FOLDED, 16 + HEAD + 2);
  assert.deepEqual(movedBox(box, 0, 5000, 1200, 800), { ...box, y: 800 - 460 }, "unfolded: its whole height stays in view");
  assert.deepEqual(movedBox(box, 0, 5000, 1200, 800, true), { ...box, y: 800 - FOLDED }, "folded: down to the lower edge, and the height it opens to is kept");
  assert.deepEqual(boxIn({ ...box, y: 800 - FOLDED }, 1200, 800), { ...box, y: 800 - 460 }, "opened again there, it comes up into view");
  assert.deepEqual(boxByKey(box, "ArrowDown", false, 1200, 130, true), { ...box, h: LEAST.h, y: 130 - FOLDED }, "moved by keys the same way");
  assert.equal(boxByKey(box, "ArrowDown", true, 1200, 800, true), null, "folded, a height is not sized unseen");
  assert.deepEqual(boxByKey(box, "ArrowRight", true, 1200, 800, true), { ...box, w: 400 + STEP }, "its width is seen, and is sized");
  assert.deepEqual(boxByKey({ ...box, y: 700 }, "ArrowRight", true, 1200, 800, true), { ...box, y: 700, w: 400 + STEP }, "sizing the width does not lift it");
  const panel = read("src/features/drawer/Drawer.tsx");
  assert.match(panel, /movedBox\(h\.from, dx, dy, room\.w, room\.h, folded\)/);
  assert.match(panel, /boxByKey\(box, e\.key, e\.shiftKey, room\.w, room\.h, folded\)/);
  assert.match(panel, /if \(hold\.current && held\) setPlacing\(\{ box: held \}\);/, "kept once, when the pointer lets go");
  assert.match(panel, /onKeyDown=\{byKey\}/, "a floating panel is moved and sized from the keyboard too");
  assert.match(panel, /if \(folded && !floats\)\s+return \(\s+<aside ref=\{host\} aria-label="Details" data-place=\{place\} data-folded=""/);
});
