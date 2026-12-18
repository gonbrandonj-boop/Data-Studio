import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { GameViewState } from "../../src/lib/api.ts";
import { BOX_EDGES, deviceRect, fieldBounds, follow, gameHovers, gameViewBlocked, heard, hoverLabel, newest, notSaved, outlineOf, picturePixel, problemCovers, startPoint, throttle, toGameCamera, type Seen } from "../../src/features/gameview/gameView.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the studio's camera goes to the game with z turned back and a look point 10 steps ahead", () => {
  assert.deepEqual(toGameCamera({ x: 1, y: 2, z: 3 }, { x: 0, y: 0, z: -1 }), { eye: [1, 2, -3], target: [1, 2, 7] });
});

test("device_rect_rounds_and_never_sends_zero", () => {
  assert.equal(deviceRect({ left: 10.4, top: 20.6, width: 300.5, height: 0.4 }, 1.5), null);
  assert.deepEqual(deviceRect({ left: 10.4, top: 20.6, width: 300.5, height: 200 }, 1.5), { x: 16, y: 31, width: 451, height: 300 });
  assert.equal(deviceRect({ left: 0, top: 0, width: 0, height: 200 }, 1), null);
  assert.equal(deviceRect({ left: 0, top: 0, width: 300, height: 200 }, 0), null);
  assert.deepEqual(deviceRect({ left: 0, top: 0, width: 6000, height: 200 }, 2), { x: 0, y: 0, width: 8192, height: 400 });
});

test("Game is greyed with the reason where no view tool is found", () => {
  assert.equal(gameViewBlocked("public"), null);
  assert.equal(gameViewBlocked(null), "The 3D view did not start on this PC: the Output panel says why.");
});

test("a greyed Game says why in words on the page, not only in its tooltip, on both map pages", () => {
  const sw = read("src/features/gameview/GameViewSwitch.tsx");
  assert.match(sw, /\{why !== null && <p role="note" className="([^"]*)" data-selectable>\{why\}<\/p>\}/);
  const shown = sw.match(/<p role="note" className="([^"]*)"/)?.[1] ?? "";
  for (const hides of ["sr-only", "hidden", "truncate", "line-clamp"]) assert.ok(!shown.includes(hides), hides);
  // Both pages give the switch their reason: the server map's and the old client's.
  assert.match(read("src/features/servermap/MapTab.tsx"), /<GameViewSwitch game=\{game\} why=\{noGame\} onGame=\{setGame\} \/>/);
  assert.match(read("src/features/legacy/LegacyMap3D.tsx"), /<GameViewSwitch game=\{game\} why=\{why\} onGame=\{setChosen\} \/>/);
});
test("each event counts for the start it is of: a late stopped from the tool before is not this start's", () => {
  const event = (state: GameViewState["state"], revision?: number, reason?: string): GameViewState => ({ state, revision, reason });
  const start: Seen = { revision: 2, answered: false, state: "starting", reason: null };
  const steps: [GameViewState, Partial<Seen> | null][] = [
    [event("starting", 2), null],
    [event("stopped", undefined, "The view tool stopped"), null], // the old tool's, said after this start's `starting`
    [event("ready", 1), null], // an older start's
  ];
  let seen = start;
  for (const [e, change] of steps) {
    seen = heard(seen, e);
    assert.deepEqual(seen, { ...start, ...change }, JSON.stringify(e));
  }
  seen = { ...seen, answered: true };
  seen = heard(seen, event("ready", 2));
  assert.deepEqual(seen, { revision: 2, answered: true, state: "ready", reason: null });
  seen = heard(seen, event("updating", 3));
  assert.equal(seen.state, "ready");
  seen = heard(seen, event("stopped", undefined, "The view tool did not answer in 5 s, so it was stopped"));
  assert.deepEqual(seen, { revision: 2, answered: true, state: "stopped", reason: "The view tool did not answer in 5 s, so it was stopped" });
  // The first reason stays, and nothing but a new start leaves `stopped`.
  assert.deepEqual(heard(seen, event("stopped", undefined, "The view tool stopped")), seen);
  assert.deepEqual(heard(seen, event("ready", 2)), seen);
  // A stop the studio asked for names no reason.
  assert.deepEqual(heard({ ...start, answered: true }, event("stopped")), { ...start, answered: true, state: "stopped", reason: null });
});

test("calls to the view tool wait for the one under way, and only the newest of those that waited is sent", async () => {
  const later = () => new Promise((r) => setTimeout(r, 0));
  const sent: number[] = [], answer: ((ok: boolean) => void)[] = [];
  const send = newest((n: number) => {
    sent.push(n);
    return new Promise<void>((ok, no) => answer.push((yes) => (yes ? ok() : no(new Error("refused")))));
  });
  send(1);
  send(2);
  send(3);
  await later();
  assert.deepEqual(sent, [1]);
  answer.shift()!(false); // a refusal does not stop the next one
  await later();
  assert.deepEqual(sent, [1, 3]);
  answer.shift()!(true);
  await later();
  assert.deepEqual(sent, [1, 3]);
  send(4);
  await later();
  assert.deepEqual(sent, [1, 3, 4]);
});


test("a placement is named by its kind, capitalised, its row and its model", () => {
  const hit = { list: 1, kind: "building", row: 12, model: "house_02.SMOD", center: [1, 2, 3] as [number, number, number], radius: 4 };
  assert.equal(hoverLabel(hit), "Building 12: house_02.SMOD");
  assert.equal(hoverLabel(null), "");
  // A map's environment objects have no row (NoRow).
  assert.equal(hoverLabel({ ...hit, kind: "environment", row: 0xffffffff, model: "tree_01.SMOD" }), "Environment: tree_01.SMOD");
});

test("throttle calls at most once per window and keeps the last value", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout", "Date"] });
  const got: number[] = [];
  const f = throttle(100, (n: number) => got.push(n));
  f(1);
  f(2);
  f(3);
  assert.deepEqual(got, [1]);
  t.mock.timers.tick(99);
  assert.deepEqual(got, [1]);
  t.mock.timers.tick(1);
  assert.deepEqual(got, [1, 3]);
  f(4); // inside the window the last call opened
  assert.deepEqual(got, [1, 3]);
  t.mock.timers.tick(100);
  assert.deepEqual(got, [1, 3, 4]);
  t.mock.timers.tick(500);
  f(5); // after a quiet window: at once
  assert.deepEqual(got, [1, 3, 4, 5]);
});
test("the pointer's pixel in the picture counts whole device pixels from its corner, and none outside it", () => {
  const rect = { x: 16, y: 31, width: 451, height: 300 };
  assert.deepEqual(picturePixel(rect, 10.67, 20.67, 1.5), { x: 0, y: 0 });
  assert.deepEqual(picturePixel(rect, 310.4, 220.6, 1.5), { x: 449, y: 299 });
  assert.equal(picturePixel(rect, 311.4, 100, 1.5), null);
  assert.equal(picturePixel(rect, 10, 100, 1.5), null);
});

test("after a start the camera goes first, then the look, each answered, and only then the box", async () => {
  const later = () => new Promise((r) => setTimeout(r, 0));
  const said: string[] = [], answer: (() => void)[] = [];
  const asked = (what: string) => () => (said.push(what), new Promise<void>((ok) => answer.push(ok)));
  const done = follow({ camera: asked("camera"), look: asked("look"), show: () => said.push("show"), place: () => said.push("place") });
  await later();
  assert.deepEqual(said, ["camera"]);
  answer.shift()!();
  await later();
  assert.deepEqual(said, ["camera", "look"]);
  answer.shift()!();
  await done;
  assert.deepEqual(said, ["camera", "look", "show", "place"]);
});

test("a value given to newest is answered when its call, or the newer one sent in its place, returns", async () => {
  const later = () => new Promise((r) => setTimeout(r, 0));
  const answer: (() => void)[] = [], done: number[] = [];
  const send = newest((_: number) => new Promise<void>((ok) => answer.push(ok)));
  void send(1).then(() => done.push(1));
  void send(2).then(() => done.push(2));
  void send(3).then(() => done.push(3));
  await later();
  answer.shift()!();
  await later();
  assert.deepEqual(done, [1]);
  answer.shift()!(); // 3, sent in the place of 2
  await later();
  assert.deepEqual(done, [1, 2, 3]);
});

test("a map problem of the studio's own does not cover the game picture, nor hide the game view's alert and lines", () => {
  const seen = (state: Seen["state"]): Seen => ({ revision: 1, answered: true, state, reason: null });
  assert.equal(problemCovers(null), true); // Studio chosen: the problem is the box's
  // A tool that stopped keeps its alert, Start again and Studio view, under a notice of the problem.
  assert.equal(problemCovers(seen("stopped")), false);
  for (const s of ["starting", "ready", "updating"] as const) assert.equal(problemCovers(seen(s)), false, s);
  assert.match(read("src/features/servermap/MapStage.tsx"), /\{problem && problemCovers\(says\) \? \(/);
});

test("the start point is where the camera's view meets the ground, kept inside the map", () => {
  const dir = (x: number, y: number, z: number) => { const l = Math.hypot(x, y, z); return { x: x / l, y: y / l, z: z / l }; };
  // The overview of map 1: outside the field, looking in and down; the ray meets the ground inside it.
  const overview = toGameCamera({ x: 1024, y: 900, z: -1500 }, dir(0, -0.6, 0.8));
  const [x, z] = startPoint(overview, 2048);
  assert.ok(x >= 0 && x <= 2048 && z >= 0 && z <= 2048, `${x}, ${z}`);
  assert.deepEqual([x, z], [1024, 300]); // 900 down at 0.6 per 0.8 along: 1200 along, toward the game z 300
  // Over the map looking straight down: its own x and z. The game's z is the studio's turned back.
  assert.deepEqual(startPoint(toGameCamera({ x: 300, y: 500, z: -700 }, { x: 0, y: -1, z: 0 }), 2048), [300, 700]);
  // Looking at the sky: its own x and z, clamped.
  assert.deepEqual(startPoint(toGameCamera({ x: 300, y: 500, z: -700 }, dir(0, 1, 0)), 2048), [300, 700]);
  assert.deepEqual(startPoint(toGameCamera({ x: -50, y: 500, z: 3000 }, dir(0, 0.5, 1)), 2048), [0, 0]);
  // The ground crossing outside the field is clamped too.
  assert.deepEqual(startPoint(toGameCamera({ x: 2000, y: 100, z: 0 }, dir(1, -0.1, 0)), 2048), [2048, 0]);
});

// The game view on a map the studio cannot read itself.

test("no camera that is not a finite place is sent to the game", () => {
  const down = { x: 0, y: -1, z: 0 };
  assert.equal(toGameCamera({ x: 0, y: -Infinity, z: 0 }, down), null); // From above on empty bounds
  assert.equal(toGameCamera({ x: 1, y: 2, z: 3 }, { x: NaN, y: 0, z: 0 }), null);
  assert.equal(toGameCamera({ x: Infinity, y: 2, z: 3 }, down), null);
  assert.deepEqual(toGameCamera({ x: 1, y: 2, z: 3 }, down), { eye: [1, 2, -3], target: [1, -8, -3] });
});

test("with no map of its own the 3D box frames the field of the size the page knows, else keeps its camera", () => {
  // In three.js's space, z turned: the game's field [0, side] x [0, side] at y 0.
  assert.deepEqual(fieldBounds(1024), { min: [0, 0, -1024], max: [1024, 0, 0] });
  for (const side of [0, -5, NaN, Infinity]) assert.equal(fieldBounds(side), null, String(side));
  const stage = read("src/features/servermap/MapStage.tsx");
  // From above and the first look take the map's own bounds, else that field, else nothing (the camera stays).
  assert.match(stage, /const bounds = \(\) => \(!box\.isEmpty\(\) \? box : boxOf\(fieldBounds\(stage\.side\)\)\);/);
  assert.match(stage, /above: \(\) => \{\s+const b = bounds\(\);\s+if \(!b\) return;/);
  assert.match(stage, /mine\.side = side;\s+if \(!mine\.map\) mine\.overview\(\);/);
});

test("Settings names no tool path: the 3D view is built into the studio", () => {
  const settings = read("src/features/GameViewSettings.tsx");
  assert.match(settings, /Built into the studio \(Direct3D 11\)/);
  assert.doesNotMatch(settings, /pickFile|prefsSetViewTool|native_world_view/);
  assert.doesNotMatch(read("src/lib/api.ts"), /viewTool|prefs_set_view_tool|toolPath/);
});

test("a picture not saved is said once, with the path and why", () => {
  assert.equal(notSaved("D:\\save\\locked.png", "Access is denied. (os error 5)"), "The picture was not saved to D:\\save\\locked.png: Access is denied. (os error 5)");
  assert.equal(notSaved(null, "The dialog did not open"), "The picture was not saved: The dialog did not open");
  assert.match(read("src/features/gameview/useGameView.ts"), /toast\("error", notSaved\(path, errorMessage\(e\)\)\)/);
});

test("a click on the game's picture and the end of a load do not need the studio's own map", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  const click = page.slice(page.indexOf("const onClick = "), page.indexOf("// ---- pointing ----"));
  const choose = click.indexOf("gv.choose(x)");
  assert.ok(choose > 0 && choose < click.indexOf("aim(x)"), "the game's card is asked for before the studio aims");
  // The sign that a map is loading goes when the load fails.
  assert.match(read("src/features/servermap/MapStage.tsx"), /if \(stop\.signal\.aborted\) return;\s+setLoading\(false\);\s+mine\.clear\(\);/);
});

test("the game names and outlines only what no button, gesture, server thing or client place has", () => {
  assert.equal(gameHovers({ buttons: 0, gesture: false, studio: false }), true);
  assert.equal(gameHovers({ buttons: 1, gesture: false, studio: false }), false, "a drag or a look around");
  assert.equal(gameHovers({ buttons: 0, gesture: true, studio: false }), false, "a move, turn, size or drawing tool");
  assert.equal(gameHovers({ buttons: 0, gesture: false, studio: true }), false, "the studio's own pick wins");
  // Both map pages ask it, and the server map's click shows the game's card only where no server thing is.
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /gv\.pointAt\(gameHovers\(\{ buttons: at\.buttons, gesture, studio: !!hit \|\| \(cp\.on && cp\.mv\.under\(at\)\) \}\) \? at : null\)/);
  assert.match(page, /const gesture = holds \|\| drawing \|\| drag\.moving \|\| cp\.mv\.pointer\.moving \|\| g\.dragging\(\);/);
  assert.match(page, /x\.detail <= 1 && !server && x\.target instanceof HTMLCanvasElement\) gv\.choose\(x\)/);
  assert.match(read("src/features/legacy/LegacyMap3D.tsx"), /gv\.pointAt\(gameHovers\(\{ buttons: x\.buttons, gesture: moving, studio: mv\.under\(x\) \}\) \? x : null\)/);
});

test("the outline is the placement's own box, after a rest, and never a sphere's white cube", () => {
  // A box 2 wide, 4 high and 6 deep, turned nowhere, at x 10.
  const corners = [0, 1, 2, 3, 4, 5, 6, 7].map((i): [number, number, number] => [10 + (i & 1 ? 2 : 0), i & 2 ? 4 : 0, i & 4 ? 6 : 0]);
  const hit = { list: 1, kind: "building", row: 3, model: "house.SMOD", center: [11, 2, 3] as [number, number, number], radius: 40, corners };
  assert.equal(outlineOf(hit, false), null, "not while the pointer moves");
  assert.equal(outlineOf({ ...hit, corners: undefined }, true), null, "an older tool's hit: no box at all");
  assert.equal(outlineOf({ ...hit, corners: corners.slice(0, 7) }, true), null);
  assert.equal(outlineOf({ ...hit, corners: corners.map((c, i) => (i === 3 ? [NaN, 0, 0] : c)) }, true), null);
  assert.equal(outlineOf(null, true), null);
  const lines = outlineOf(hit, true)!;
  assert.equal(lines.length, 12 * 2 * 3, "12 edges");
  // Every edge runs along one axis, as long as the box's side there; z is turned for three.js.
  const lengths = [];
  for (let k = 0; k < lines.length; k += 6) lengths.push(Math.hypot(lines[k + 3]! - lines[k]!, lines[k + 4]! - lines[k + 1]!, lines[k + 5]! - lines[k + 2]!));
  assert.deepEqual(lengths.sort(), [2, 2, 2, 2, 4, 4, 4, 4, 6, 6, 6, 6]);
  assert.ok(lines.filter((_, k) => k % 3 === 2).every((z) => z <= 0));
  assert.equal(new Set(BOX_EDGES.map((e) => e.join())).size, 12);
  const hook = read("src/features/gameview/useGameView.ts");
  assert.doesNotMatch(hook, /BoxGeometry|#ffffff|hit\.radius/);
  assert.match(hook, /outline\.raycast = \(\) => \{\};/);
  assert.match(hook, /setTimeout\(\(\) => setRested\(true\), OUTLINE_REST\)/);
});
