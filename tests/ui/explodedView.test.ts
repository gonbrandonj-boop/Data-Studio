// The exploded view: where a model's parts stand when they are drawn apart, what a separation, a drag and the keys
// mean, and that the room is wired to the stage (Direction D v31, `viewport11.jsx`). The rule for where the parts go
// is ours: the reference has a table for its own demo model's five part names.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { apartAt, boxOf, choosePart, clampSpread, dragSpread, explodeOff, GAP, isExplodeKey, partOffsets, roomKey, SLID, SPREAD_FIRST, STYLES, toggleSpread, TWEEN_MS, tweenAt, ZOOM, zoomBy, type PartBox } from "../../src/features/record/explodeRules.ts";

const box = (min: [number, number, number], max: [number, number, number]): PartBox => ({ min, max });
const key = (k: string, more: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat: boolean }> = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more });
const near = (a: number, b: number) => Math.abs(a - b) < 1e-9;

test("a part's box is the box round its points, and a part without points has none", () => {
  assert.deepEqual(boxOf([0, 1, 2, -3, 5, 1, 2, 2, 9]), { min: [-3, 1, 1], max: [2, 5, 9] });
  assert.equal(boxOf([]), null);
  assert.equal(boxOf([1, 2]), null);
  assert.equal(boxOf([0, 0, 0, NaN, 1, 1]), null, "a point that is no number: the part is left where it is");
});

test("the parts go apart along the model's longest side, in their order along it, until a gap stands between each two", () => {
  // A blade over a guard over a grip, touching: ten high together.
  const sword = [box([-1, 4, -1], [1, 10, 1]), box([-2, 3, -1], [2, 4, 1]), box([-1, 0, -1], [1, 3, 1])];
  const off = partOffsets(sword);
  assert.ok(off.every((o) => o[0] === 0 && o[2] === 0), "nothing moves across the line");
  const gap = 10 * GAP;
  // The grip is lowest and goes back by half of what the blade goes forward; the guard stands between.
  assert.ok(near(off[2]![1], -gap) && near(off[1]![1], 0) && near(off[0]![1], gap));
  // After the move each part clears the one before it by the gap exactly.
  assert.ok(near(sword[1]!.min[1] + off[1]![1] - (sword[2]!.max[1] + off[2]![1]), gap));
  assert.ok(near(sword[0]!.min[1] + off[0]![1] - (sword[1]!.max[1] + off[1]![1]), gap));
  // Parts already further apart than the gap keep their distance: nothing is pulled together.
  const far = partOffsets([box([0, 0, 0], [1, 1, 1]), box([0, 9, 0], [1, 10, 1])]);
  assert.deepEqual(far, [[0, 0, 0], [0, 0, 0]]);
});

test("parts that share one middle stand side by side in the file's order, and a part inside another clears it", () => {
  // Three shells round one point, widest side X: in the file's order along X.
  const shells = [box([-2, -1, -1], [2, 1, 1]), box([-2, -1, -1], [2, 1, 1]), box([-2, -1, -1], [2, 1, 1])];
  const off = partOffsets(shells);
  assert.ok(off[0]![0] < off[1]![0] && off[1]![0] < off[2]![0]);
  assert.ok(near(off[1]![0], 0) && near(off[0]![0], -off[2]![0]), "round the model's middle");
  assert.ok(near(off[1]![0] - off[0]![0], 4 + 4 * GAP), "each its own width and the gap from the one before");
  // A small part inside a long one: it is moved past the long one's end, not left inside it.
  const inside = partOffsets([box([0, 0, 0], [1, 10, 1]), box([0, 5.5, 0], [1, 6.5, 1])]);
  assert.ok(near(1 * 5.5 + inside[1]![1] - (10 + inside[0]![1]), 10 * GAP));
  // One part, no part, or parts without a size: nothing moves.
  assert.deepEqual(partOffsets([box([0, 0, 0], [1, 1, 1])]), [[0, 0, 0]]);
  assert.deepEqual(partOffsets([]), []);
  assert.deepEqual(partOffsets([null, box([0, 0, 0], [1, 1, 1]), null]), [[0, 0, 0], [0, 0, 0], [0, 0, 0]]);
  assert.deepEqual(partOffsets([box([1, 1, 1], [1, 1, 1]), box([1, 1, 1], [1, 1, 1])]), [[0, 0, 0], [0, 0, 0]]);
  // A part without points keeps its place among those that move.
  const withGap = partOffsets([box([0, 0, 0], [1, 5, 1]), null, box([0, 5, 0], [1, 10, 1])]);
  assert.deepEqual(withGap[1], [0, 0, 0]);
  assert.ok(withGap[0]![1] < 0 && withGap[2]![1] > 0);
});

test("a separation is a whole number from 0 to 100, and the parts stand that part of the way", () => {
  assert.equal(SPREAD_FIRST, 84);
  assert.equal(clampSpread(-4), 0);
  assert.equal(clampSpread(140), 100);
  assert.equal(clampSpread(41.6), 42);
  assert.equal(clampSpread(NaN), 0);
  assert.deepEqual([...apartAt([[0, 2, 0], [4, 0, -2]], 50)], [0, 1, 0, 2, 0, -1]);
  assert.deepEqual([...apartAt([[0, 2, 0]], 0)], [0, 0, 0], "together: every part at its own place");
  assert.deepEqual([...apartAt([[0, 2, 0]], 100)], [0, 2, 0]);
  // A drag on a part: 0.42 for each pixel, in tens with Shift, never out of the range.
  assert.equal(dragSpread(84, -100, false), 42);
  assert.equal(dragSpread(84, 100, false), 100);
  assert.equal(dragSpread(40, 10, false), 44);
  assert.equal(dragSpread(40, 10, true), 40);
  assert.equal(dragSpread(40, 20, true), 50);
  assert.equal(SLID, 3);
  // X: together when apart at all, else apart as the room opens. The glide ends on the number it goes to.
  assert.equal(toggleSpread(84), 0);
  assert.equal(toggleSpread(1), 0);
  assert.equal(toggleSpread(0), 84);
  assert.equal(TWEEN_MS, 330);
  assert.equal(tweenAt(84, 0, 0), 84);
  assert.equal(tweenAt(84, 0, 165), 42, "half way in time is half way there");
  assert.equal(tweenAt(84, 0, 330), 0);
  assert.equal(tweenAt(0, 84, 9000), 84);
  assert.ok(tweenAt(0, 84, 40) < 84 * (40 / 330), "it starts slowly");
});

test("a part chosen again is let go, and another one stays alone if one was", () => {
  assert.deepEqual(choosePart({ part: null, alone: false }, 2), { part: 2, alone: false });
  assert.deepEqual(choosePart({ part: 2, alone: false }, 2), { part: null, alone: false });
  assert.deepEqual(choosePart({ part: 2, alone: true }, 3), { part: 3, alone: true });
  assert.deepEqual(choosePart({ part: 2, alone: true }, 2), { part: null, alone: false }, "the part alone chosen again: all of them");
  assert.deepEqual([...STYLES], ["Material", "Clay", "Wireframe"]);
});

test("the room's keys: letters anywhere in it, the arrows, digits and zoom keys on the picture", () => {
  assert.deepEqual(roomKey(key("Escape"), false, 3), { do: "escape" });
  assert.deepEqual(roomKey(key("Escape", { ctrlKey: true }), false, 3), { do: "escape" }, "Escape whatever is held");
  assert.deepEqual(roomKey(key("f"), false, 3), { do: "frame" });
  assert.deepEqual(roomKey(key("I"), false, 3), { do: "isolate" });
  assert.deepEqual(roomKey(key("l"), false, 3), { do: "labels" });
  assert.deepEqual(roomKey(key("x"), false, 3), { do: "toggle" });
  assert.equal(roomKey(key("x", { repeat: true }), false, 3), null, "held down: once");
  assert.equal(roomKey(key("x", { ctrlKey: true }), true, 3), null);
  assert.equal(roomKey(key("f", { altKey: true }), true, 3), null);
  // Off the picture (a button, the slider) the arrows and digits are that control's own.
  assert.equal(roomKey(key("ArrowRight"), false, 3), null);
  assert.equal(roomKey(key("2"), false, 3), null);
  const five = (5 * Math.PI) / 180, fifteen = (15 * Math.PI) / 180;
  assert.deepEqual(roomKey(key("ArrowRight"), true, 3), { do: "turn", yaw: five, pitch: 0 });
  assert.deepEqual(roomKey(key("ArrowLeft", { shiftKey: true }), true, 3), { do: "turn", yaw: -fifteen, pitch: 0 });
  assert.deepEqual(roomKey(key("ArrowDown"), true, 3), { do: "turn", yaw: 0, pitch: five });
  assert.deepEqual(roomKey(key("ArrowUp"), true, 3), { do: "turn", yaw: 0, pitch: -five });
  assert.deepEqual(roomKey(key("+"), true, 3), { do: "zoom", by: 1.1 });
  assert.deepEqual(roomKey(key("="), true, 3), { do: "zoom", by: 1.1 });
  assert.deepEqual(roomKey(key("-"), true, 3), { do: "zoom", by: 0.9 });
  assert.deepEqual(roomKey(key("1"), true, 3), { do: "part", part: 0 });
  assert.deepEqual(roomKey(key("3"), true, 3), { do: "part", part: 2 });
  assert.equal(roomKey(key("4"), true, 3), null, "no fourth part");
  assert.equal(roomKey(key("0"), true, 3), null);
  assert.deepEqual(ZOOM, { least: 55, most: 300 });
  assert.equal(zoomBy(100, 1.1), 110);
  assert.equal(zoomBy(290, 1.1), 300);
  assert.equal(zoomBy(58, 0.9), 55);
});

test("the view is offered for a model of two parts or more, by X on the stage and a button of its column", () => {
  assert.equal(explodeOff(2, true), null);
  assert.match(explodeOff(1, true)!, /one part/);
  assert.match(explodeOff(0, false)!, /No model/);
  assert.equal(isExplodeKey(key("x")), true);
  assert.equal(isExplodeKey(key("X", { shiftKey: true })), true);
  assert.equal(isExplodeKey(key("x", { ctrlKey: true })), false);
  assert.equal(isExplodeKey(key("x", { repeat: true })), false);
  const tools = readFileSync("src/features/record/StageTools.tsx", "utf8");
  assert.match(tools, /id: "explode", icon: Component, name: "Exploded view", .*keys: "X", off: p\.zoom === null \? NOTHING : p\.explode\.off, run: \(\) => explode\(\)/);
  assert.match(tools, /if \(p\.explode && p\.zoom !== null && isExplodeKey\(e\)\) return void \(took\(\), p\.explode\.off === null && explode\(\)\);/);
  // What is in use on the stage is put away first.
  assert.match(tools, /const explode = \(\) => \(use\(null\), setLabels\(false\), setSurface\(null\), p\.setClean\(false\), p\.explode\?\.run\(\)\);/);
  const stage = readFileSync("src/features/record/RecordStage.tsx", "utf8");
  assert.match(stage, /explode=\{\{ off: explodeOff\(meshes\.length, Boolean\(shown\) && !problem\), run: \(\) => setExploded\(true\) \}\}/);
  assert.match(stage, /\{exploded && tools && meshes\.length > 1 && <ExplodedView meshes=\{meshes\} /);
  assert.match(stage, /useEffect\(\(\) => setExploded\(false\), \[index\]\);/);
});

test("the room moves only the drawing: the view takes the parts' offsets and frames them at their furthest", () => {
  const view = readFileSync("src/components/ModelViewport.tsx", "utf8");
  // The offsets are set on the parts as they are drawn, after the geometry and before the camera is fitted.
  assert.match(view, /c\.root\.children\.forEach\(\(o, i\) => o\.position\.set\(apart\?\.\[i \* 3\] \?\? 0, apart\?\.\[i \* 3 \+ 1\] \?\? 0, apart\?\.\[i \* 3 \+ 2\] \?\? 0\)\);/);
  assert.ok(view.indexOf("}, [apart, meshes, era]);") > view.indexOf("}, [meshes, era]);"));
  assert.ok(view.indexOf("}, [apart, meshes, era]);") < view.indexOf("if (fitKey !== undefined) fit();"));
  const room = readFileSync("src/features/record/ExplodedView.tsx", "utf8");
  // Measured once for a model, not with every frame of a motion.
  assert.match(room, /const offsets = useMemo\(\(\) => partOffsets\(meshes\.map\(\(m\) => boxOf\(m\.positions\)\)\), \[shape\]\);/);
  // The camera is put with the parts at 100, whatever the separation; a part alone is framed where it is.
  assert.match(room, /const apart = useMemo\(\(\) => apartAt\(offsets, frame\.full && !alone \? 100 : spread\), \[offsets, spread, frame\.full, alone\]\);/);
  assert.match(room, /fitKey=\{`\$\{shape\}#\$\{frame\.n\}`\}/);
  // A press on a part never reaches the view under it; Escape undoes a drag, then a part alone, then closes.
  assert.match(room, /onPointerDownCapture=\{onDown\}/);
  assert.match(room, /escape\.current = \(\) => void \(undo\(\) \|\| \(alone \? setChosen\(\(now\) => \(\{ \.\.\.now, alone: false \}\)\) : onClose\(\)\)\);/);
  assert.match(room, /if \(e\.key === "Tab" \|\| e\.key === "Escape"\) return;/);
  assert.match(room, /e\.stopPropagation\(\); \/\/ what is behind the room hears none of its keys/);
  // With a part chosen the others are drawn dim, as the design does, and the chosen one has its label whatever
  // the six-label limit leaves out. No floor is under parts that stand in the air.
  assert.match(room, /<ModelViewport stage afloat dimRest turned=\{0\.24\} /);
  assert.match(view, /if \(dim && sel != null && sel !== i\) mat\.color\.set\(opt\.textured && map \? DIM\.textured : DIM\.plain\);/);
  assert.match(view, /mat\.emissive\.set\(sel === i && !dim \? 0x3a2c10 : 0x000000\);/);
  assert.match(readFileSync("src/components/stage.ts", "utf8"), /floor\.visible = !afloat;/);
  assert.match(readFileSync("src/features/record/StageParts.tsx", "utf8"), /layLabels\(anchors, box\.width, box\.height, told\.current\.picked \?\? null\)/);
  // The model does not turn by itself in the room.
  assert.match(room, /onTurning=\{\(on\) => void \(on && view\.current\?\.spin\(false\)\)\}/);
  assert.match(room, /role="dialog" aria-modal="true" aria-label="Exploded view"/);
});
