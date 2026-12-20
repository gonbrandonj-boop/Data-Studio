// What moves on the 3D map page: a vertex model's frames and a standing clip's poses as the game counts them, the moving
// buildings (MANI rows) among the placed models, what the page says of them, and how the page plays them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CLIP_RATE, frameClock, GameFrames, MOST_POSES, poseAt, vaniStepped, WholeMs, type GameRate } from "../../src/features/servermap/anim/frames.ts";
import { Moving } from "../../src/features/servermap/anim/moving.ts";
import { MOTION_FACTS, motionState, motionWords } from "../../src/features/servermap/anim/facts.ts";
import type { ManiRule } from "../../src/features/servermap/anim/maniMotion.ts";
import { MANI, motionFile, placed, placingLists, type PlacingDoc } from "../../src/features/servermap/clientModels.ts";
import { Places } from "../../src/features/servermap/livePlaces.ts";
import { shapeOf } from "../../src/features/servermap/modelPick.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number) => ({ x, y, z });
const at = (x: number, z: number) => ({ position: v(x, 0, z), forward: v(0, 0, 1), up: v(0, 1, 0) });
const zero = v(0, 0, 0);
/** The same numbers, a -0 being a 0. */
const same = (a: ArrayLike<number> | null | undefined, b: ArrayLike<number> | null, words?: string) => assert.deepEqual(a && Array.from(a, (n) => n + 0), b && Array.from(b, (n) => n + 0), words);
const still: ManiRule = {
  interval: 33, swing: 0, swingAxis: zero, swingLimit: 0, swingStep: 0, swingPause: 0, orbit: 0, orbitAxis: zero, orbitStep: 0, orbitRadius: 0,
  spin: 0, spinAxis: zero, spinStep: 0, move: 0, movePause: 0, moveDirection: zero, moveSpeed: 0, moveAcceleration: 0, moveDistance: 0,
};
const lift: ManiRule = { ...still, move: 1, moveDirection: v(0, 1, 0), moveDistance: 10, moveSpeed: 1, moveAcceleration: 1 };
const wheel: ManiRule = { ...still, spin: 1, spinAxis: v(0, 0, 1), spinStep: 0.5 };
/** A map with two buildings named, and MANI rows `rows` over the motions `motions`. */
const docOf = (rows: { building: number; animation: number; x: number }[], motions = ["lift.MANI", "wheel.MANI"]): PlacingDoc =>
  ({
    placements: [{ names: ["Mill.SMOD", "Gate.SMOD"], rows: [{ index: 0, placement: at(100, 100) }] }, ...Array.from({ length: 6 }, () => ({ names: [], rows: [] }))],
    objects: [],
    maniAssets: motions,
    maniRows: rows.map((r) => ({ building: r.building, animation: r.animation, placement: at(r.x, 0) })),
  }) as unknown as PlacingDoc;

test("a vertex model goes on one frame once the milliseconds reach its file's, and begins again after its last", () => {
  const c = frameClock();
  // 100 ms a frame at 60 pictures a second: 16 whole milliseconds a picture, so the 7th reaches 100.
  const shown = Array.from({ length: 14 }, () => (vaniStepped(c, 16.7, 100, 3), c.frame));
  assert.deepEqual(shown, [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 2]);
  assert.equal(c.time, 0, "what was over the 100 is dropped");
  assert.equal(vaniStepped(c, 500, 100, 3), true, "a long picture goes on one frame, never more");
  assert.equal(c.frame, 0, "after the last comes the first");
  assert.equal(vaniStepped(frameClock(), 500, 100, 1), false, "a file of one frame shows nothing new");
});

test("a fast screen's frames lose no part of a millisecond: the part is owed to the next frame", () => {
  // Seen in the real app: about 475 frames a second, and a 33 ms motion stepping every 48 ms while the parts were dropped.
  const fast = new WholeMs();
  let whole = 0;
  for (let i = 0; i < 1000; i++) whole += fast.take(1.5);
  assert.equal(whole, 1500, "a thousand frames of 1.5 ms are 1500 ms, not 1000");
  const faster = new WholeMs(), given = Array.from({ length: 5 }, () => faster.take(0.4));
  assert.deepEqual(given, [0, 0, 1, 0, 1], "under a millisecond a frame it still goes on");
  assert.equal(new WholeMs().take(16.7), 16);
  assert.equal(new WholeMs().take(-5), 0, "a clock that went back gives nothing");
  // A 100 ms vertex model at those 1.5 ms frames goes on a frame every 100 ms: 67 frames, not 100.
  const c = frameClock(), clock = new WholeMs();
  let frames = 0;
  while (!vaniStepped(c, clock.take(1.5), 100, 3)) frames++;
  assert.equal(frames + 1, 67);
});

test("the game's frames are counted at 60 or 30 a second, whatever the page's own frames are", () => {
  // The game counts a frame's whole milliseconds, dt = ftol(g_dt * 1000) (0x454FB7): 16 at 60 frames a second, 33 at 30.
  assert.equal(new GameFrames(60).dt, 16);
  assert.equal(new GameFrames(30).dt, 33);
  const frames = (rate: GameRate, page: number, ms: number) => {
    const g = new GameFrames(rate);
    let n = 0;
    for (let t = 0; t < ms; t += page) n += g.take(page);
    return n;
  };
  // A fast screen (2.5 ms a frame), a usual one (16 ms) and a slow one (40 ms): the same game frames in ten seconds.
  for (const page of [2.5, 16, 40]) {
    assert.equal(frames(60, page, 10_000), 600, `60 a second on ${page} ms frames`);
    assert.equal(frames(30, page, 10_000), 300, `30 a second on ${page} ms frames`);
  }
  // A page frame as long as the longest counted (100 ms) is six of the game's at 60, three at 30; a clock that went
  // back gives none.
  assert.equal(new GameFrames(60).take(100), 6);
  assert.equal(new GameFrames(30).take(100), 3);
  assert.equal(new GameFrames(60).take(-50), 0);
  // What the choice changes (QUESTIONS.md 12): a 33 ms vertex model steps once its counted milliseconds reach 33. At
  // 60 frames a second that is every third frame (16, 32, 48), 20 steps a second; at 30 every frame, 30 a second.
  const steps = (rate: GameRate) => {
    const g = new GameFrames(rate), c = frameClock();
    let n = 0;
    for (let t = 0; t < 1000; t += 2.5) for (let k = g.take(2.5); k > 0; k--) n += Number(vaniStepped(c, g.dt, 33, 1000));
    return n;
  };
  assert.equal(steps(60), 20);
  assert.equal(steps(30), 30);
  // The page: a kept choice beside the switch, the game's 60 first, and the clock is told it.
  const hook = read("src/features/servermap/anim/useMapMotion.ts"), page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /useKept<GameRate>\("server-maps:play-rate", 60\)/);
  assert.match(page, /useMapMotion\(handle, map, crowdDrawn, playOn, playRate\)/);
  assert.match(page, /<PlayRate rate=\{playRate\} set=\{setPlayRate\} \/>/);
  const choice = read("src/features/servermap/anim/PlayRate.tsx");
  assert.match(choice, /As the game at 60 frames a second/);
  assert.match(choice, /As at 30 frames a second/);
  assert.match(hook, /game = new GameFrames\(rate\)/);
  assert.match(hook, /for \(let k = frames; k > 0; k--\) moved = map\.animate\(game\.dt\) \|\| moved;/);
  // The standing clips go by the time itself (frame += g_dt * 30, 0x439390): the same at either rate.
  assert.match(hook, /crowd\.current\?\.animate\(ms\)/);
});

test("a standing clip shows the pose kept at or before the game's frame, and starts again at its end", () => {
  const all = { count: 10, step: 1, frames: 10 };
  assert.equal(CLIP_RATE, 30);
  assert.deepEqual([0, 0.5 / 30, 1 / 30, 9.9 / 30, 10 / 30, 25 / 30].map((s) => poseAt(s, all)), [0, 0, 1, 9, 0, 5]);
  // A clip of 97 frames kept every third: 33 poses.
  const long = { count: 33, step: 3, frames: 97 };
  assert.deepEqual([0, 2 / 30, 3 / 30, 96 / 30, 97 / 30].map((s) => poseAt(s, long)), [0, 0, 1, 32, 0]);
  assert.equal(poseAt(5, { count: 1, step: 1, frames: 0 }), 0, "a clip of one frame has the one pose");
  assert.ok(MOST_POSES >= 30, "a second of a clip is kept frame by frame");
});

test("the moving buildings are a list of their own: list 0's building at the MANI row's place", () => {
  const lists = placingLists(docOf([{ building: 1, animation: 0, x: 5 }, { building: 7, animation: 0, x: 6 }, { building: 0, animation: 9, x: 7 }, { building: -1, animation: 0, x: 8 }]));
  const mani = lists.find((l) => l.layer === MANI)!;
  assert.equal(lists.at(-1), mani, "after the lists of placed models and the objects");
  assert.deepEqual([mani.group, mani.count], [MANI, 4]);
  assert.equal(mani.file(0), "entity\\building\\gate.smod");
  assert.deepEqual([mani.file(1), mani.file(2), mani.file(3)], ["", "", ""], "a building or a motion outside its list draws nothing, as a -1 does in the game");
  assert.equal(mani.placement(0).position.x, 5);
  assert.equal(motionFile("Lift.MANI"), "entity\\mani\\lift.mani");
  // A doc that gives no MANI rows has no such list (the tests and pages that place only the lists).
  assert.equal(placingLists({ placements: [], objects: [] } as unknown as PlacingDoc).some((l) => l.layer === MANI), false);
});

test("a moving building is drawn once its motion is read, where the motion puts it, and steps with the clock", () => {
  const moving = new Moving(), places = new Places(), doc = docOf([{ building: 0, animation: 0, x: 5 }, { building: 1, animation: 1, x: 50 }]);
  places.poser = (layer, row, placement) => (layer === MANI ? moving.matrix(row, placement) : undefined);
  assert.deepEqual(moving.follow(doc.maniRows!, doc.maniAssets!), { unread: ["entity\\mani\\lift.mani", "entity\\mani\\wheel.mani"], changed: true });
  const first = places.sync(doc);
  assert.deepEqual(first.files, ["entity\\building\\mill.smod"], "only list 0's own row is drawn: no motion is read yet");
  assert.equal(places.placeOf(MANI, 0)!.batch, null);
  assert.deepEqual(moving.counts(), { read: 0, named: 2 });
  assert.equal(moving.moves(), false);

  // The lift's motion arrives: its row joins the mill's file in the moving group, at its start.
  moving.learn("entity\\mani\\lift.mani", lift);
  const posed = places.repose(MANI);
  assert.deepEqual(posed.batches.map((b) => b.key), [`entity\\building\\mill.smod|${MANI}`]);
  assert.deepEqual(posed.files, ["entity\\building\\mill.smod"], "the group's batch is new; its file is read once all the same");
  same(places.placeOf(MANI, 0)!.matrix, placed(at(5, 0)));
  assert.equal(places.placeOf(MANI, 1)!.batch, null, "the wheel's motion is not read: nothing of it is drawn");
  assert.deepEqual(moving.counts(), { read: 1, named: 2 });
  assert.equal(moving.moves(), true);

  // A frame too short to step changes nothing; the next one lifts the row by its speed.
  assert.equal(moving.step(10), false);
  assert.equal(moving.step(30), true);
  const batch = places.repose(MANI).batches[0]!;
  const lifted = places.placeOf(MANI, 0)!;
  same(lifted.matrix!.slice(12, 15), [5, 1, 0]);
  same(batch.matrices.slice(lifted.slot * 16 + 12, lifted.slot * 16 + 15), [5, 1, 0], "the instance the picture uploads");
  assert.ok(batch.from <= batch.to, "its slot is marked to upload");

  // It is picked where it is now, not where its row stands.
  places.setShape("entity\\building\\mill.smod", shapeOf([{ positions: [-1, 0, -1, 1, 0, -1, 1, 0, 1, -1, 0, 1], indices: [0, 1, 2, 0, 2, 3] }])!);
  const hit = places.pick({ from: v(5, 50, 0), way: v(0, -1, 0) }).find((h) => h.layer === MANI)!;
  assert.equal(hit.distance, 49);

  // Standing still again: as the game starts it.
  assert.equal(moving.restart(), true);
  places.repose(MANI);
  same(places.placeOf(MANI, 0)!.matrix, placed(at(5, 0)));
  assert.equal(moving.restart(), false, "nothing had left its start");
});

test("a row keeps its state while it names the same motion, and a hidden row stays hidden through a new pose", () => {
  const moving = new Moving(), places = new Places(), doc = docOf([{ building: 0, animation: 0, x: 5 }, { building: 1, animation: 0, x: 9 }]);
  places.poser = (layer, row, placement) => (layer === MANI ? moving.matrix(row, placement) : undefined);
  moving.follow(doc.maniRows!, doc.maniAssets!);
  moving.learn("entity\\mani\\lift.mani", lift);
  const hidden = (layer: string, row: number) => layer === MANI && row === 1;
  places.sync(doc, hidden);
  moving.step(40);
  moving.step(40);
  places.repose(MANI);
  assert.equal(places.placeOf(MANI, 0)!.matrix![13], 2);
  assert.equal(places.placeOf(MANI, 1)!.batch, null, "hidden rows are not brought back by a pose");

  // Row 0 is dragged: the same motion, so it goes on from where it was. Row 1 now names the wheel: it starts again.
  const dragged = docOf([{ building: 0, animation: 0, x: 6 }, { building: 1, animation: 1, x: 9 }]);
  assert.deepEqual(moving.follow(dragged.maniRows!, dragged.maniAssets!), { unread: ["entity\\mani\\wheel.mani"], changed: true });
  moving.learn("entity\\mani\\wheel.mani", wheel);
  places.sync(dragged);
  places.repose(MANI);
  same(places.placeOf(MANI, 0)!.matrix!.slice(12, 15), [6, 2, 0]);
  same(places.placeOf(MANI, 1)!.matrix, placed(at(9, 0)), "a spin's start is the still model");
  assert.deepEqual(moving.follow(dragged.maniRows!, dragged.maniAssets!), { unread: [], changed: false });
  // A motion the client does not have is asked once, and its row is never drawn.
  moving.learn("entity\\mani\\lift.mani", null);
  places.repose(MANI);
  assert.equal(places.placeOf(MANI, 0)!.batch, null);
  assert.deepEqual(moving.counts(), { read: 1, named: 2 });
});

test("the buildings counted are the ones in the picture: not a hidden row, one with no building, or one no motion places", () => {
  const moving = new Moving(), places = new Places();
  // Five rows: a lift, a row hidden by the list, a row whose building is not in list 0, a row whose motion the client
  // lacks, and a row whose move has no length (the game divides by it: no number comes of it).
  const rows = [{ building: 0, animation: 0, x: 1 }, { building: 1, animation: 0, x: 2 }, { building: 9, animation: 0, x: 3 }, { building: 0, animation: 1, x: 4 }, { building: 0, animation: 2, x: 5 }];
  const doc = docOf(rows, ["lift.MANI", "wheel.MANI", "nowhere.MANI"]);
  places.poser = (layer, row, placement) => (layer === MANI ? moving.matrix(row, placement) : undefined);
  moving.follow(doc.maniRows!, doc.maniAssets!);
  const all = () => true, hidden = (layer: string, row: number) => layer === MANI && row === 1;
  places.sync(doc, hidden);
  assert.equal(places.drawn(MANI, all), 0, "no motion is read yet: nothing of them is drawn");
  moving.learn(motionFile("lift.MANI"), lift);
  moving.learn(motionFile("wheel.MANI"), null);
  moving.learn(motionFile("nowhere.MANI"), { ...lift, moveDistance: 0 });
  moving.step(40);
  places.repose(MANI);
  assert.deepEqual(moving.counts(), { read: 4, named: 5 }, "four rows name a motion that reads");
  assert.equal(moving.naming(new Set([motionFile("lift.MANI")])), 3, "the rows that wait while the lift's motion is read");
  assert.equal(places.drawn(MANI, (file) => file !== "entity\\building\\mill.smod"), 0, "the placed rows whose building is not read yet: none of another file");
  assert.equal(places.drawn(MANI, all), 1, "and one of them is in the picture");
  assert.equal(places.drawn(MANI, () => false), 0, "none while its building's model is not read");
  assert.equal(places.drawn("building", all), 1, "list 0's own row is not one of them");
  // Shown again, the hidden row is drawn too.
  places.sync(doc, () => false);
  assert.equal(places.drawn(MANI, all), 2);
});

test("the page says what moves, and tells the game's rules from its own approximations", () => {
  assert.equal(motionWords({ buildings: 0, named: 0, vertex: 0, reading: 0, clips: 0, left: 0, failed: [] }), "nothing on this map moves");
  assert.equal(motionWords({ buildings: 3, named: 3, reading: 0, vertex: 1, clips: 14, left: 0, failed: [] }), "3 moving buildings, 1 vertex model, 14 standing clips");
  // What is not drawn or not read is said, not left out of the count.
  assert.equal(motionWords({ buildings: 1, named: 4, reading: 0, vertex: 0, clips: 0, left: 2, failed: [] }), "1 of 4 moving buildings (3 not drawn), 2 looks left still");
  // While a map opens, a row whose motion or building is still being read is not called "not drawn".
  assert.equal(motionWords({ buildings: 0, named: 5, reading: 5, vertex: 0, clips: 0, left: 0, failed: [] }), "0 of 5 moving buildings (5 being read)");
  assert.equal(motionWords({ buildings: 2, named: 5, reading: 2, vertex: 0, clips: 0, left: 0, failed: [] }), "2 of 5 moving buildings (2 being read, 1 not drawn)");
  assert.equal(motionWords({ buildings: 0, named: 0, reading: 0, vertex: 0, clips: 2, left: 0, failed: ["a.ani: it is cut short"] }), "2 standing clips, 1 standing clip not read");
  // Seen in the real app: the page came back under the Game picture with the switch on, and said "Playing" over a still map.
  assert.deepEqual([motionState(true, false), motionState(false, false), motionState(true, true), motionState(false, true)], ["Playing", "Standing still", "Not played in the Game picture", "Not played in the Game picture"]);
  // Every proven fact names where in the game it is proven; every approximation says why it is one.
  for (const f of MOTION_FACTS.verified) assert.match(f.by, /0x[0-9A-F]{6}/, f.what);
  for (const f of MOTION_FACTS.approximate) assert.ok(f.by.length > 20, f.what);
  const note = read("src/features/servermap/anim/MotionNote.tsx");
  assert.match(note, /Proven by Episode 6's game/);
  assert.match(note, /The studio's own: approximate/);
});

test("the page plays them by its own clock, only while the switch is on and the page is seen", () => {
  const hook = read("src/features/servermap/anim/useMapMotion.ts"), page = read("src/features/servermap/MapPage.tsx");
  // A kept switch in the picture's list, and in the menus.
  assert.match(page, /useKept\("server-maps:play-animations", true\)/);
  assert.match(page, /<MapSwitch on=\{playOn\} name="Play animations"/);
  assert.match(page, /name: "Play animations", on: playOn/);
  assert.match(page, /useMapMotion\(handle, map, crowdDrawn, playOn, playRate\)/);
  // The clock: each drawn frame's milliseconds, none while the page is hidden or the game's own picture is shown; a
  // picture only when something changed; everything stands again when it is switched off.
  assert.match(hook, /requestAnimationFrame\(tick\)/);
  assert.match(hook, /document\.hidden \|\| stage\.mode !== "studio"\) return/);
  assert.match(hook, /if \(moved \|\| stood\) stage\.draw\(\)/);
  assert.match(hook, /cancelAnimationFrame\(frame\);\s+map\.rest\(\);/);
  assert.match(hook, /LONGEST_FRAME = 100/);
  assert.match(hook, /const real = before \? Math\.min\(LONGEST_FRAME, now - before\) : 0, ms = clock\.take\(real\), frames = game\.take\(real\)/);
  // The models of the client's map: the poser asks the motion, a vertex model's frames are read with its file.
  const scene = read("src/features/servermap/clientScene.ts");
  assert.match(scene, /places\.poser = \(layer, row, placement\) => \(layer === MANI \? moving\.matrix\(row, placement\) : undefined\)/);
  assert.match(scene, /await framesOf\(file, info\.modelId\)/);
  // One file's frames at a time, so that the map's 256 MiB is counted before the next is asked; each file asked once.
  assert.match(scene, /const mine = waiting\.of\(framesTurn\.then\(async \(\) => \{\n      if \(keptFrames >= MOST_FRAME_BYTES\) return \(miss\(/);
  assert.match(scene, /files = \[\.\.\.new Set\(files\)\]\.filter\(\(f\) => !asked\.has\(f\)\)/);
  assert.match(scene, /const buildings = places\.drawn\(MANI, \(file\) => !!read\.get\(file\)\?\.length\)/);
  assert.match(scene, /vaniStepped\(v\.clock, ms, v\.frames\.milliseconds, v\.frames\.frames\.length\)/);
  // The monsters and NPCs: the standing clip's poses, read once a look is drawn.
  const crowd = read("src/features/servermap/crowd.ts");
  assert.match(crowd, /modelsApi\.clipPoses\(archiveId, like\.look\.parts, like\.look\.clip!, MOST_POSES\)/);
  assert.match(crowd, /poseAt\(this\.seconds, /);
  // A clip that does not read is kept with its reason and shown, never dropped.
  assert.match(crowd, /const why = `\$\{like\.look\.clip\}: \$\{errorMessage\(e\)\}`;\n\s+if \(!stop\.aborted && !this\.failed\.includes\(why\)\) this\.failed = \[\.\.\.this\.failed, why\]/);
  assert.match(read("src/features/servermap/anim/MotionNote.tsx"), /said\.failed\.map/);
  // The answers' counts are checked against the answer's size before anything is made from them.
  assert.match(read("src/lib/legacy/modelsApi.ts"), /if \(at \+ each \* count !== buf\.byteLength\) throw short\(\)/);
  // A batch that moves while it is not drawn keeps one waiting range, not one a frame.
  assert.match(scene, /const start = b\.from \* 16, end = \(b\.to \+ 1\) \* 16, waiting = d\.at\.updateRanges\[0\]/);
});
