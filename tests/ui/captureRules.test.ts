// The icon capture (Direction D v31, `capture27.jsx`): how a look frames the model, what a drag, the wheel and the
// keys do, going back and forth, the backdrops, and that the room is wired to the stage and writes only when asked.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  BACKDROPS, backdropOf, baseOf, cameraOf, captureFile, compassMarks, crestShown, crossesFrame, dragLook, drawnCount, FIT_MARGIN, FIT_SCALE, frameKey, isBroader, isLong, LIMITS, lookFirst, MASTER, ONE_STEP_MS, OUT_FIRST, OUT_SIDES,
  neighboursOf, outSaid, redoLook, RINGS, roomKey, roundTurn, SAFE, sameLook, SIDE_TURN, sparks, stepLook, stepsOf, STEPS_MOST, strayed, tidyLook, undoLook, wheelLook, type Base, type Look,
} from "../../src/features/record/captureRules.ts";
import { frameOf, squareOf } from "../../src/lib/legacy/iconPicture.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const key = (k: string, more: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat: boolean; isComposing: boolean }> = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more });
const near = (a: number, b: number, by = 1e-9) => Math.abs(a - b) < by;
const BASE: Base = { to: [1, 2, 3], far: 10, turn: 0.5 };
const first = (): Look => ({ ...lookFirst(false), base: BASE });

test("the backdrops, sizes and first look are the design's", () => {
  assert.deepEqual(BACKDROPS.map((b) => [b.name, b.centre, b.mid, b.edge, b.accent]).slice(0, 4), [
    ["Aurora", "#4079b1", "#112d56", "#030b1d", "#75d2ff"],
    ["Ember", "#b15037", "#552039", "#180d1c", "#ffc776"],
    ["Tide", "#348881", "#0f3844", "#041020", "#63ffe4"],
    ["Eclipse", "#7b55b8", "#352260", "#0f0c27", "#d4a2ff"],
  ]);
  assert.equal(BACKDROPS[4]?.clear, true);
  assert.equal(backdropOf("no such").id, "aurora", "an unknown backdrop is the first");
  assert.deepEqual([...OUT_SIDES], [32, 64, 128, 256, 512]);
  assert.equal(OUT_FIRST, 64);
  assert.equal(MASTER, 512);
  const l = lookFirst(false);
  assert.deepEqual([l.orbit, l.pitch, l.roll, l.scale, l.x, l.y, l.backdrop, l.crest, l.gain, l.aim], [22, 7, 0, 87, 0, 0, "aurora", true, 100, 0]);
  assert.equal(lookFirst(true).roll, 45, "a long model lies along the frame's diagonal");
  assert.deepEqual([LIMITS.scale.least, LIMITS.scale.most, LIMITS.pitch.least, LIMITS.pitch.most, LIMITS.move.least, LIMITS.move.most], [42, 150, -80, 80, -35, 35]);
  assert.equal(SAFE, 0.0625, "the guide's safe square is the icon's own margin");
  assert.ok(FIT_MARGIN > SAFE && near(1 - 2 * FIT_MARGIN, FIT_SCALE / 100), "a fitted model is 87 in 100 of the frame, inside the safe square");
});

test("a long picture is a long model; a square one is not", () => {
  assert.equal(isLong(90, 20), true);
  assert.equal(isLong(20, 90), true);
  assert.equal(isLong(60, 40), false);
  assert.equal(isLong(0, 0), false);
});

test("a look's numbers stay where their controls can hold them", () => {
  const l = tidyLook({ ...first(), orbit: 190, pitch: 200, roll: -181, scale: 500, x: 80, y: -80, gain: 9, aim: 540, backdrop: "nowhere" });
  assert.deepEqual([l.orbit, l.pitch, l.roll, l.scale, l.x, l.y, l.gain, l.aim, l.backdrop], [-170, 80, 179, 150, 35, -35, 50, 180, "aurora"]);
  assert.equal(roundTurn(180), 180);
  assert.equal(roundTurn(-180), -180);
  assert.equal(roundTurn(360), 0);
  assert.equal(tidyLook({ ...first(), scale: NaN, orbit: Infinity }).scale, 87);
  assert.equal(tidyLook({ ...first(), scale: NaN, orbit: Infinity }).orbit, 0);
  const cleared = tidyLook({ ...first(), backdrop: "clear", crest: true });
  assert.equal(crestShown(cleared), false, "no compass on nothing");
  assert.equal(crestShown({ ...cleared, backdrop: "ember" }), true, "and it is back with the next backdrop: the wish is kept");
  assert.equal(crestShown({ ...first(), crest: false }), false);
  assert.equal(tidyLook(first()).base, BASE, "the fit it is measured from is kept as it is");
});

test("the camera of the look a fit was made for is the fit's own camera", () => {
  const l = { ...first(), pitch: 0, orbit: 0 };
  const cam = cameraOf(l, BASE, 28);
  assert.deepEqual(cam.to, [1, 2, 3]);
  assert.ok(near(cam.at[0], 1) && near(cam.at[1], 2) && near(cam.at[2], 13));
  assert.equal(cam.turn, 0.5);
  assert.equal(cam.roll, 0);
  // And back: the base read off that camera is the base.
  const back = baseOf({ at: cam.at, to: cam.to, turn: cam.turn }, l);
  assert.ok(near(back.far, 10) && near(back.turn, 0.5));
});

test("pitch lifts the camera on its circle, scale brings it nearer, orbit turns the model", () => {
  const up = cameraOf({ ...first(), pitch: 90, orbit: 0 }, BASE, 28);
  assert.ok(near(up.at[1], 12) && near(up.at[2], 3, 1e-6), "straight above at the same distance");
  const big = cameraOf({ ...first(), pitch: 0, orbit: 0, scale: 174 }, BASE, 28);
  assert.ok(near(big.at[2] - big.to[2], 5), "twice the size: half as far");
  const turned = cameraOf({ ...first(), orbit: 90 }, BASE, 28);
  assert.ok(near(turned.turn, 0.5 + Math.PI / 2));
});

test("a move slides what the camera looks at across the picture, along the picture's own right and up", () => {
  const wide = 2 * Math.tan((28 * Math.PI) / 360) * 10;
  // Right by a tenth of the frame: the camera goes left by as much, and looks straight on still.
  const right = cameraOf({ ...first(), pitch: 0, orbit: 0, x: 10 }, BASE, 28);
  assert.ok(near(right.to[0], 1 - wide / 10) && near(right.to[1], 2) && near(right.at[0], right.to[0]));
  // Down by a tenth: the camera goes up.
  const down = cameraOf({ ...first(), pitch: 0, orbit: 0, y: 10 }, BASE, 28);
  assert.ok(near(down.to[1], 2 + wide / 10) && near(down.to[0], 1));
  // With the picture rolled a quarter clockwise the camera's own right is the world's down: a move right in the
  // picture slides the camera along the world's upright.
  const rolled = cameraOf({ ...first(), pitch: 0, orbit: 0, roll: 90, x: 10 }, BASE, 28);
  assert.ok(near(rolled.to[0], 1, 1e-9) && near(Math.abs(rolled.to[1] - 2), wide / 10), "along the upright, by a tenth of the frame");
  assert.ok(near(rolled.roll, Math.PI / 2));
});

test("a drag orbits by 0.6 and 0.45 degrees a pixel; in Move it slides by the part of the frame gone", () => {
  const l = first();
  const o = dragLook(l, 10, 20, false, 400);
  assert.deepEqual([o.orbit, o.pitch], [28, 16]);
  assert.equal(dragLook(l, 0, 1000, false, 400).pitch, 80, "the pitch stops at its end");
  const m = dragLook(l, 40, -20, true, 400);
  assert.deepEqual([m.x, m.y, m.orbit], [10, -5, 22]);
  assert.equal(dragLook(l, 4000, 0, true, 400).x, 35);
});

test("the wheel scales by three hundredths a notch", () => {
  assert.equal(wheelLook(first(), -100).scale, 90);
  assert.equal(wheelLook(first(), 100).scale, 84);
  assert.equal(wheelLook({ ...first(), scale: 149 }, -1).scale, 150);
  assert.equal(wheelLook(first(), 0).scale, 87);
});

test("the room's keys: Ctrl+S saves, Ctrl+Z and Ctrl+Y go back and forth", () => {
  assert.deepEqual(roomKey(key("s", { ctrlKey: true })), { do: "export" });
  assert.equal(roomKey(key("s", { ctrlKey: true, repeat: true })), null, "held down, it asks once");
  assert.deepEqual(roomKey(key("z", { ctrlKey: true })), { do: "undo" });
  assert.deepEqual(roomKey(key("Z", { ctrlKey: true, shiftKey: true })), { do: "redo" });
  assert.deepEqual(roomKey(key("y", { metaKey: true })), { do: "redo" });
  assert.equal(roomKey(key("s")), null);
  assert.equal(roomKey(key("z", { ctrlKey: true, altKey: true })), null, "AltGr is not Ctrl");
});

test("the frame's keys: arrows go round by five degrees, with Shift or in Move they slide by a hundredth; F, G, P", () => {
  const l = first();
  const right = frameKey(key("ArrowRight"), l, false);
  assert.ok(right?.do === "look" && right.look.orbit === 27 && right.of === "orbit");
  const up = frameKey(key("ArrowUp"), l, false);
  assert.ok(up?.do === "look" && up.look.pitch === 2);
  const slid = frameKey(key("ArrowLeft", { shiftKey: true }), l, false);
  assert.ok(slid?.do === "look" && slid.look.x === -1 && slid.look.orbit === 22);
  const moved = frameKey(key("ArrowDown"), l, true);
  assert.ok(moved?.do === "look" && moved.look.y === 1);
  assert.deepEqual(frameKey(key("f"), l, false), { do: "fit" });
  assert.deepEqual(frameKey(key("G"), l, false), { do: "guides" });
  assert.deepEqual(frameKey(key("p"), l, false), { do: "pixels" });
  assert.equal(frameKey(key("f", { ctrlKey: true }), l, false), null);
  assert.equal(frameKey(key("f", { altKey: true }), l, false), null);
  assert.equal(frameKey(key("g", { repeat: true }), l, false), null);
  assert.equal(frameKey(key("x"), l, false), null);
});

test("each thing changed is one step back, however far it was dragged; sixty-four steps at most", () => {
  let s = stepsOf(first());
  s = stepLook(s, { ...s.now, scale: 90 }, "scale", 1000);
  s = stepLook(s, { ...s.now, scale: 95 }, "scale", 1100);
  s = stepLook(s, { ...s.now, scale: 99 }, "scale", 1200);
  assert.equal(s.past.length, 1, "one drag of the slider");
  s = stepLook(s, { ...s.now, orbit: 40 }, "orbit", 1300);
  assert.equal(s.past.length, 2, "another thing");
  s = stepLook(s, { ...s.now, orbit: 50 }, "orbit", 1300 + ONE_STEP_MS + 1);
  assert.equal(s.past.length, 3, "the same thing, later");
  assert.equal(stepLook(s, s.now, "orbit", 9000), s, "no change is no step");
  const back = undoLook(s);
  assert.equal(back.now.orbit, 40);
  assert.equal(back.next.length, 1);
  assert.equal(redoLook(back).now.orbit, 50);
  assert.equal(undoLook(stepsOf(first())).past.length, 0);
  // A change after going back drops what was ahead.
  assert.equal(stepLook(back, { ...back.now, roll: 9 }, "roll", 20000).next.length, 0);
  // A change right after going back is its own step, whatever was changed before.
  assert.equal(stepLook(back, { ...back.now, orbit: 41 }, "orbit", 1300).past.length, back.past.length + 1);
  let many = stepsOf(first());
  for (let i = 0; i < 80; i++) many = stepLook(many, { ...many.now, orbit: (i % 100) - 50 }, `o${i}`, i);
  assert.equal(many.past.length, STEPS_MOST);
  assert.equal(sameLook(first(), first()), true);
});

test("the compass and the sparks are the same every time", () => {
  const marks = compassMarks();
  assert.equal(marks.ticks.length, 64);
  assert.equal(marks.diamonds.length, 8);
  assert.deepEqual(marks.ticks[0]!.map((v) => Math.round(v)), [256, 87, 256, 76], "the first tick stands at the top, the longer one");
  assert.deepEqual(marks.ticks[1]!.map((v) => Math.round(Math.hypot(v - 256, 0))).length, 4);
  const len = (t: number[]) => Math.hypot(t[2]! - t[0]!, t[3]! - t[1]!);
  assert.ok(near(len(marks.ticks[8]!), 11, 1e-6) && near(len(marks.ticks[9]!), 7, 1e-6));
  assert.deepEqual(marks.diamonds[0]!.map(([x, y]) => [Math.round(x), Math.round(y)]), [[256, 67], [263, 51], [256, 35], [249, 51]]);
  assert.deepEqual([...RINGS], [165, 185, 189]);
  const a = sparks(), b = sparks();
  assert.equal(a.length, 94);
  assert.deepEqual(a, b);
  assert.ok(a.every((s) => s.x >= 0 && s.x < 512 && s.y >= 0 && s.y < 512 && s.r >= 0.25 && s.r <= 1.7));
  assert.equal(a.filter((s) => s.cross).length, 9);
});

test("a camera the view moved by itself has strayed; the look's own has not", () => {
  const want = cameraOf(first(), BASE, 28);
  assert.equal(strayed({ at: want.at, to: want.to, turn: want.turn }, want), false);
  assert.equal(strayed({ at: want.at, to: want.to, turn: want.turn + 2 * Math.PI }, want), false, "a whole turn more is the same turn");
  assert.equal(strayed({ at: [want.at[0] + 1e-6, want.at[1], want.at[2]], to: want.to, turn: want.turn }, want), false, "the orbit's own rounding");
  assert.equal(strayed({ at: [want.at[0] + 0.5, want.at[1], want.at[2]], to: want.to, turn: want.turn }, want), true);
  assert.equal(strayed({ at: want.at, to: [want.to[0], want.to[1] + 0.5, want.to[2]], turn: want.turn }, want), true);
  assert.equal(strayed({ at: want.at, to: want.to, turn: want.turn + 0.1 }, want), true);
});

test("a fit that moved nothing is no step", () => {
  const s = stepsOf(first());
  assert.equal(stepLook(s, { ...s.now, base: { to: [1, 2, 3], far: 10, turn: 0.5 } }, "fit", 5), s, "the same base in other bytes");
  assert.equal(stepLook(s, { ...s.now, base: { to: [1, 2, 3], far: 11, turn: 0.5 } }, "fit", 5).past.length, 1);
  assert.equal(sameLook({ ...first(), base: null }, first()), false);
});

test("the icons beside the 32 pixel picture are the next ones of the row's own sheet", () => {
  const cells = ["a", "a", "a", "b", "a", "a", "a", "a"].map((file, value) => ({ value, cell: { file } }));
  assert.deepEqual(neighboursOf(cells, 1).map((c) => c.value), [2, 4, 5, 6], "the ones after it, another sheet's left out");
  assert.deepEqual(neighboursOf(cells, 6).map((c) => c.value), [2, 4, 5, 7], "at the list's end the ones before make up the four");
  assert.deepEqual(neighboursOf(cells, 3).map((c) => c.value), [], "a sheet with one icon has no neighbour");
  assert.deepEqual(neighboursOf(cells, -1), []);
  assert.deepEqual(neighboursOf(cells, 0, 2).map((c) => c.value), [1, 2]);
});

test("a model stored edge-on is first shown from its side, at the stage's own turn for what a hand holds", () => {
  const picture = (drawn: number) => Uint8Array.from({ length: 16 * 4 }, (_, i) => (i % 4 === 3 && i / 4 < drawn ? 255 : 0));
  assert.equal(drawnCount(picture(5)), 5);
  assert.equal(drawnCount(Uint8Array.from([0, 0, 0, 24, 0, 0, 0, 25])), 1, "a faint edge is not the model");
  assert.equal(isBroader(100, 149), false);
  assert.equal(isBroader(100, 150), true);
  assert.equal(isBroader(0, 1), false, "nothing drawn as stored: one pixel from the side is not a side");
  assert.equal(SIDE_TURN, Math.PI / 2 - 0.35);
  assert.match(read("src/features/record/RecordStage.tsx"), /const WEAPON = Math\.PI \/ 2 - 0\.35,/, "the stage's own turn");
  assert.match(read("src/features/record/CaptureRoom.tsx"), /if \(sideAsked\.current === undefined && seen && flat\.base\) \{/, "only where the caller turned nothing itself");
});

test("a model on the frame's edge crosses it", () => {
  const side = 8, rgba = new Uint8ClampedArray(side * side * 4);
  rgba[(3 * side + 3) * 4 + 3] = 255;
  assert.equal(crossesFrame(rgba, side), false);
  rgba[(3 * side + 7) * 4 + 3] = 255;
  assert.equal(crossesFrame(rgba, side), true);
  const faint = new Uint8ClampedArray(side * side * 4);
  faint[3] = 10;
  assert.equal(crossesFrame(faint, side), false, "the soft edge of a line is not the model");
  assert.equal(crossesFrame(new Uint8ClampedArray(5), side), false);
});

test("the file offered and the status line", () => {
  assert.equal(captureFile("Dragon Sword", "item/sword.3DO", 64), "Dragon-Sword-64.png");
  assert.equal(captureFile("  ", "Item\\A1_001.3DO", 128), "A1_001-128.png");
  assert.equal(captureFile("a/b:c", null, 32), "a_b_c-32.png");
  assert.equal(captureFile("", null, 32), "icon-32.png");
  assert.equal(outSaid(64, "ember"), "64 × 64 px · Ember");
  assert.equal(outSaid(512, "clear"), "512 × 512 px · Transparent");
});

test("a framed picture is the view's middle square, nothing cut or moved", () => {
  // Four wide, two high, bytes: one lit pixel at (1, 0), the left of the middle square.
  const pixels = new Uint8Array(4 * 2 * 4);
  pixels.set([255, 0, 0, 255], (0 * 4 + 1) * 4);
  const framed = frameOf(pixels, 4, 2, 255, 2);
  assert.ok(framed);
  assert.deepEqual([...framed!.slice(0, 4)], [255, 0, 0, 255], "where it was framed: top left of the square");
  assert.equal(framed![7], 0);
  // The cut picture of the same puts it in the middle and fills the square.
  const cut = squareOf(pixels, 4, 2, 255, 2, 0);
  assert.ok(cut && cut[3] === 255 && cut[7] === 255, "cut to the model, it fills the square");
});

test("the room is wired to the stage's Capture, frames by the view's own handle, and writes only when asked", () => {
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /draw: \(button\) => button\(\(\) => setCapturing\(mayCapture\), !mayCapture\),/);
  assert.match(stage, /useEffect\(\(\) => setCapturing\(false\), \[index\]\);/, "another row has it closed");
  assert.match(stage, /const mayCapture = Boolean\(tools\?\.icon && shown && !problem && archiveId !== undefined && meshes\.length > 0 && answered === index && shown\.target === target && !shown\.target\.heldBy && edits\.length === 0 && !skinModel\);/, "only of the row's own model, drawn for this row");
  assert.match(stage, /useEffect\(\(\) => void \(mayCapture \|\| setCapturing\(false\)\), \[mayCapture\]\);/, "and it does not come back by itself");
  assert.match(stage, /alpha=\{shown\.target\.alpha \?\? undefined\} turned=\{kind === "held" \? WEAPON : kind === "cloak" \? CAPE : BODY\} hidden=\{hidden\} doubleSided=\{!cull\} \/>/, "drawn as the stage draws it: its cut, its turn, its hidden parts, its faces");
  const room = read("src/features/record/CaptureRoom.tsx");
  assert.match(room, /useFocusTrap\(box, onClose\);/);
  assert.match(room, /role="dialog" aria-modal="true" aria-label="Capture icon"/);
  assert.match(room, /aria-label="Icon frame\. Arrows rotate\. Shift and arrows move\."/);
  assert.match(room, /<IconFromModel archiveId=\{archiveId\} row=\{row\} take=\{\(\) => \{ const taken = shoot\(\); return taken \? scaledTo\(taken, VIEW_SIDE\) : null; \}\}/, "the row's icon goes the one way it always went: asked first, into the change list; the picture is taken at the press");
  assert.match(room, /const taken = shoot\(\);\n    if \(!taken\) return setSaid\(/, "the PNG is of the frame as it stands at the press");
  assert.match(room, /if \(own\.current && \(\(own\.current = false\), !changed\.current\)\) return;/, "a drawing that is the picture's own and a change's at once still asks for the next picture");
  assert.match(room, /e\.stopPropagation\(\); \/\/ the view's own orbit and slide never start, with any button[^\n]*\n    if \(e\.button !== 0\) return;/);
  assert.match(room, /if \(!\(e\.target instanceof Node\) \|\| !box\.current\?\.contains\(e\.target\)\) return;/, "a question opened from the room keeps its own keys");
  assert.match(room, /const key = `\$\{row\.tableId\}\|\$\{JSON\.stringify\(row\.list\)\}\|\$\{row\.row\}\|\$\{shape\}\|\$\{\[\.\.\.hidden\]\.join\(","\)\}`;/, "a look is kept for the row and the model it framed");
  assert.match(room, /turned=\{turned\} meshes=\{meshes\} options=\{options\} handle=\{view\} hidden=\{hidden\} alphaMode=\{alpha\}/);
  assert.match(room, /if \(\+\+tries\.current >= BEGIN_TRIES\)/, "a model with nothing to show is said, not asked for ever");
  assert.match(room, /await editApi\.viewPng\(side, picture, to\)/, "the PNG is written by the studio's own saver, to the file named");
  assert.match(room, /if \(!to\) return;/, "no file named: nothing is written");
  assert.equal((room.match(/editApi\./g) ?? []).length, 1, "nothing else of the room writes");
  assert.match(room, /v\.picture\(MASTER, "framed"\)/);
  assert.match(room, /v\.fill\(FIT_MARGIN\)/);
  assert.match(room, /v\.setRoll\(cam\.roll\);\n    v\.setCamera\(\{ at: cam\.at, to: cam\.to, turn: cam\.turn \}\);/);
  const view = read("src/components/ModelViewport.tsx");
  assert.match(view, /if \(c\.roll\) \(c\.camera\.rotateZ\(c\.roll\), c\.camera\.updateMatrixWorld\(\)\);/, "the roll is given again after every update of the orbit");
  assert.equal((view.match(/aimed\(state\);/g) ?? []).length, 2, "in both places the draw loop aims the camera");
  assert.match(view, /aimAt,\n\s+setRoll, fill, pose, setPose,\n/);
  assert.match(read("src/components/stage.ts"), /rig\.rotation\.y = Number\.isFinite\(studio\.turn\) \? \(\(studio\.turn \?\? 0\) \* Math\.PI\) \/ 180 : 0;/, "the lamps turn round the model");
  assert.match(view, /\}, \[theme, era, studio\?\.light, studio\?\.gain, studio\?\.turn\]\);/);
  const draw = read("src/features/record/captureDraw.ts");
  assert.match(draw, /createRadialGradient\(249, 234, 4, 255, 240, 323\)/);
  assert.match(draw, /paint\.shadowBlur = 23;/);
  assert.match(draw, /if \(b\.clear\) return;/, "a clear backdrop paints nothing");
});
