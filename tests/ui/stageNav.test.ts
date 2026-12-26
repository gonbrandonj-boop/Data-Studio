// The stage's lower left and right edge as Direction D v31 has them: the model's axes as the camera sees them, the
// turntable, the column of inspection tools, the tools out of sight, the arrows. The rules are run; what reaches
// React and three.js is read as source and checked in the app (docs/REDESIGN.md, "The stage's axes, turntable and
// tool column").
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { halfTurns } from "../../src/components/stage.ts";
import { AXIS_MARKS, axisAt, degreesOf, navKey, radiansOf, TURN, TURN_MARKS, turnAt, turnKey } from "../../src/features/record/navRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const view = read("src/components/ModelViewport.tsx");
const tools = read("src/features/record/StageTools.tsx");
const nav = read("src/features/record/StageNav.tsx");
const stage = read("src/features/record/RecordStage.tsx");

test("an axis ends 22 out from the middle of its 64 by 64 picture, and one that points away is fainter", () => {
  assert.deepEqual(axisAt([1, 0, 0]), { x: 54, y: 32, away: false });
  assert.deepEqual(axisAt([0, 1, 0]), { x: 32, y: 10, away: false }, "up on the stage is up in the picture");
  assert.deepEqual(axisAt([0, 0, -1]), { x: 32, y: 32, away: true });
  assert.equal(axisAt([0, 0, -0.18]).away, false, "only past the reference's -0.18");
  assert.equal(axisAt([0, 0, -0.19]).away, true);
  // The reference's letters and colours, X then Y then Z.
  assert.deepEqual(AXIS_MARKS, [["X", "#ff8f88"], ["Y", "#90d89e"], ["Z", "#7ebaff"]]);
});

test("the turntable's scale runs from -180 to 180 with its middle at 0, in whole degrees or every 15th", () => {
  assert.equal(turnAt(100, 100, 360, false), -180);
  assert.equal(turnAt(280, 100, 360, false), 0);
  assert.equal(turnAt(460, 100, 360, false), 180);
  assert.equal(turnAt(291, 100, 360, false), 11);
  assert.equal(turnAt(291, 100, 360, true), 15, "snapped to the nearest 15th");
  assert.equal(turnAt(287, 100, 360, true), 0);
  assert.equal(turnAt(-999, 100, 360, false), -180, "never past the ends");
  assert.equal(turnAt(9999, 100, 360, true), 180);
  assert.equal(turnAt(50, 100, 0, false), 0, "a scale with no width moves nothing");
  assert.equal(turnAt(Number.NaN, 100, 360, false), 0);
});

test("the turntable's keys: a degree, 15 with the snap, the front, a quarter turn; never past the ends", () => {
  assert.equal(turnKey("ArrowRight", false, 0), 1);
  assert.equal(turnKey("ArrowUp", false, 0), 1);
  assert.equal(turnKey("ArrowLeft", false, 0), -1);
  assert.equal(turnKey("ArrowDown", true, 0), -15);
  assert.equal(turnKey("ArrowRight", true, 170), 180);
  assert.equal(turnKey("Home", false, 77), 0);
  assert.equal(turnKey("PageUp", false, 16), 106);
  assert.equal(turnKey("PageDown", false, -100), -180);
  assert.equal(turnKey("a", false, 0), null);
  assert.equal(turnKey("End", false, 0), null, "the scale has two ends: End names neither");
});

test("the scale has a mark every 5 degrees, a longer one every 15, and a number at each quarter turn", () => {
  assert.equal(TURN_MARKS.length, 73);
  assert.deepEqual(TURN_MARKS.filter((m) => m.says).map((m) => m.says), ["-180", "-90", "0", "90", "180"]);
  assert.equal(TURN_MARKS.filter((m) => m.long).length, 25);
  assert.deepEqual([TURN_MARKS[0]!.at, TURN_MARKS[36]!.at, TURN_MARKS[72]!.at], [0, 0.5, 1]);
  assert.deepEqual(TURN, { least: -180, most: 180, snap: 15, page: 90 });
});

test("an angle is said in whole degrees from -180 to 180, however often the model has gone round", () => {
  assert.equal(degreesOf(radiansOf(37)), 37);
  assert.equal(degreesOf(radiansOf(-180)), -180);
  assert.equal(Math.round((halfTurns(radiansOf(370)) * 180) / Math.PI), 10);
  assert.equal(Math.round((halfTurns(radiansOf(-190)) * 180) / Math.PI), 170);
  assert.equal(Math.round((halfTurns(radiansOf(3600 + 90)) * 180) / Math.PI), 90);
  assert.equal(halfTurns(Math.PI), Math.PI, "half a turn stays on the side it was reached from");
  assert.equal(halfTurns(-Math.PI), -Math.PI);
  assert.equal(halfTurns(0), 0);
});

test("on the stage the arrows go round the model, Shift slides the picture, R is the turntable and H hides the tools", () => {
  assert.deepEqual(navKey("ArrowRight", false), { kind: "nudge", yaw: 0.15, pitch: 0, pan: false });
  assert.deepEqual(navKey("ArrowLeft", false), { kind: "nudge", yaw: -0.15, pitch: 0, pan: false });
  assert.deepEqual(navKey("ArrowUp", false), { kind: "nudge", yaw: 0, pitch: -0.15, pan: false });
  assert.deepEqual(navKey("ArrowDown", true), { kind: "nudge", yaw: 0, pitch: 0.04, pan: true });
  assert.deepEqual(navKey("r", false), { kind: "turntable" });
  assert.deepEqual(navKey("R", false), { kind: "turntable" }, "Caps Lock changes nothing");
  assert.deepEqual(navKey("h", false), { kind: "hide" });
  assert.equal(navKey("r", true), null, "the letters are plain keys");
  assert.equal(navKey("g", false), null, "the stage's other keys are stageDisplay.ts's");
});

test("the viewport says how its model stands to the camera, and is turned and moved through its handle", () => {
  assert.match(view, /handle\.current = \{\n\s+fit, face, snapshot, picture, zoomTo, camera, setCamera, axes, turn, setTurn, spin: setTurning, nudge, setLens, aimAt,\n/);
  // The model's own axes, by its turn and then by the camera's.
  assert.match(view, /new THREE\.Vector3\(\.\.\.axis\)\.applyQuaternion\(c\.root\.quaternion\)\.applyQuaternion\(eye\)/);
  // Nothing drawn: nothing to say, nothing to move.
  assert.match(view, /return c && c\.root\.children\.length > 0 && c\.fitted > 0 \? c : null;/);
  assert.match(view, /return c \? halfTurns\(c\.angle - turned\) : null;/);
  // Told after every picture drawn, and of the turning; a caller with its own button leaves the stage without one.
  assert.match(view, /renderer\.render\(scene, camera\);\n\s+drawTold\.current\?\.\(\);/);
  assert.match(view, /useEffect\(\(\) => turningTold\.current\?\.\(turning\), \[turning\]\);/);
  assert.match(view, /\{!onTurning && !still && \(\n\s+<button type="button" aria-label=\{label\}/);
  // Set by hand, the model stops turning by itself; the camera never goes over the top.
  assert.match(view, /c\.turning = false;\n\s+setTurning\(false\);\n\s+turnTo\(turned \+ radians\);/);
  assert.match(view, /round\.phi = Math\.min\(Math\.PI - 0\.02, Math\.max\(0\.02, round\.phi - pitch\)\);/);
});

test("the lower left has the axes, the zoom, the ground, the turning and the turntable", () => {
  assert.match(tools, /<div data-stage-nav className="absolute bottom-1\.5 left-3 z-\[1\] flex items-end gap-1\.5">/);
  // A press on the axes goes from the front to three quarters and back, as the reference's does.
  assert.match(tools, /onClick=\{\(\) => \{ const to = side === "front" \? "angle" : "front"; p\.face\(to\); setSide\(to\); \}\}/);
  // One name whether it turns or not: the switch says which.
  assert.match(tools, /<Tool id="spin" icon=\{p\.turning \? Pause : Rotate3d\} pressed=\{p\.turning\} label="Keep the model turning" /);
  assert.match(tools, /<Tool id="turntable" icon=\{RotateCw\} title="Turntable: turn the model by degrees \(R on the stage\)" onClick=\{\(\) => turn\(true\)\} \/>/);
  // Every key of the stage keeps its button where there is room: - and + give way beside a wide pose bar.
  assert.match(tools, /const room = p\.equip\?\.on \? \["@max-\[820px\]:hidden", "@max-\[700px\]:size-\[38px\] @max-\[660px\]:hidden"\]/);
  assert.match(tools, /<span className=\{cx\("contents", room\[0\]\)\}><Tool id="zoom-out"/);
  assert.match(tools, /<span className=\{cx\("contents", room\[0\]\)\}><Tool id="zoom-in"/);
  // The axes are drawn by refs with every picture of the stage: no React state per frame.
  assert.match(nav, /return look\.drawn\(draw\);/);
  assert.match(nav, /line\?\.setAttribute\("x2", x\.toFixed\(2\)\);/);
  assert.match(nav, /mark\?\.setAttribute\("opacity", away \? "0\.65" : "1"\);/);
  assert.match(stage, /onDraw=\{tools \? \(\) => told\.current\.forEach\(\(f\) => f\(\)\) : bare\?\.onDraw\} onTurning=\{tools \? setTurning : undefined\}/);
  assert.match(stage, /const nav = useMemo\(\(\) => \(\{ view, drawn: \(f: \(\) => void\) => \(told\.current\.add\(f\), \(\) => void told\.current\.delete\(f\)\) \}\), \[\]\);/);
});

test("the turntable is a slider with its keys, takes the place of the lower tools, and gives the keyboard back", () => {
  assert.match(nav, /<div role="group" aria-label="Turntable" data-stage-turntable onKeyDown=\{onKey\} className="studio-hud absolute bottom-3 left-1\/2 z-\[3\] w-\[min\(482px,calc\(100%-28px\)\)\] -translate-x-1\/2 /);
  assert.match(nav, /role="slider" tabIndex=\{0\} aria-label="Turntable angle" aria-valuemin=\{TURN\.least\} aria-valuemax=\{TURN\.most\} aria-valuenow=\{degrees\} aria-valuetext=\{`\$\{degrees\} degrees`\}/);
  assert.match(nav, /useLayoutEffect\(\(\) => scale\.current\?\.focus\(\{ preventScroll: true \}\), \[\]\);/);
  // Escape puts a drag back before it closes anything; Shift snaps as the magnet does.
  assert.match(nav, /if \(e\.key === "Escape" && drag\.current !== null\) return void \(to\(drag\.current\), \(drag\.current = null\)\);/);
  assert.match(nav, /to\(turnAt\(e\.clientX, box\.left, box\.width, snap \|\| e\.shiftKey\)\);/);
  assert.match(nav, /const next = turnKey\(e\.key, snap \|\| e\.shiftKey, degrees\);/);
  // Back to where it opened: the camera and the model's turn, as a saved view keeps them.
  assert.match(nav, /const \[opened\] = useState\(\(\) => look\.view\.current\?\.camera\(\) \?\? null\);/);
  assert.match(nav, /onClick=\{\(\) => opened && look\.view\.current\?\.setCamera\(opened\)\}/);
  // While it is open the pose bar, the model's file and the lower left are not drawn; closing returns the keyboard.
  assert.match(tools, /\{p\.zoom !== null && !turntable && \(/);
  assert.match(tools, /\{p\.equip && !turntable && \(/);
  assert.match(tools, /\{p\.model && !turntable && \(/);
  // Opened, the model stands (its scale is read out); closed, the keyboard is the stage's.
  assert.match(tools, /const turn = \(on: boolean\) => \(setOpen\(null\), p\.point\(null\), on && \(view\(\)\?\.spin\(false\), setMode\(null\), setLabels\(false\)\), setTurntable\(on\), on \|\| back\(\)\);/);
  // Another model closes it (its camera was the other one's), and the keyboard that was on its scale stays with the stage.
  assert.match(tools, /if \(document\.activeElement\?\.closest\("\[data-stage-turntable\]"\) && here\.current\?\.parentElement\?\.contains\(document\.activeElement\)\) back\(\);\n\s+setTurntable\(false\);/);
  assert.match(stage, /look=\{nav\} turning=\{turning\} pressed=\{pressed\} of=\{`\$\{index\}:\$\{drawn\.map\(\(d\) => d\.mesh\)\.join\("\|"\)\}`\}/);
  // The stage's own keys do not act on the scale's.
  assert.match(tools, /closest\("button, input, select, textarea, \[role=menu\], \[role=dialog\], \[role=slider\], \[contenteditable=true\]"\)/);
});

test("the tool column stands at the right edge and draws no tool the stage cannot do", () => {
  assert.match(nav, /<div role="group" aria-label="Inspection tools" data-stage-rail onKeyDown=\{onKey\} className="group\/rail studio-hud absolute top-\[58px\] right-3 /);
  const rail = tools.slice(tools.indexOf("const rail: RailTool[] = ["), tools.indexOf("];", tools.indexOf("const rail: RailTool[] = [")));
  // The exploded view stands after the probe, as in the reference, where the stage's caller offers it.
  assert.deepEqual([...rail.matchAll(/\{ id: "([a-z-]+)"/g)].map((m) => m[1]), ["geometry", "lens", "probe", "explode", "ruler", "surface", "hide"]);
  // A button that opens a list is no switch: hidden parts light it, and it says what it opens and how many are shown.
  assert.match(rail, /open: open === "geometry", lit: p\.hidden\.size > 0,/);
  assert.match(nav, /aria-haspopup=\{t\.open === undefined \? undefined : "dialog"\}/);
  assert.match(rail, /id: "geometry", icon: Layers3, name: p\.hidden\.size \? `Inspect geometry · \$\{shown\} of \$\{p\.parts\.length\}` : "Inspect geometry"/);
  assert.match(rail, /id: "hide", icon: EyeOff, name: "Hide tools", [^\n]*keys: "H"/);
  // Its names open when the pointer rests on it or the keyboard is in it, and never over an open list.
  assert.match(nav, /const wide = !quiet && "@min-\[330px\]:group-hover\/rail:w-\[186px\] @min-\[330px\]:group-hover\/rail:delay-\[340ms\] @min-\[330px\]:group-has-\[:focus-visible\]\/rail:w-\[186px\]";/);
  assert.match(tools, /<StageRail tools=\{rail\} quiet=\{open !== null \|\| turntable \|\| mode !== null \|\| labels\} \/>/);
  // Each button has its name, its key, and what it does on hover; Up and Down go from tool to tool.
  assert.match(nav, /aria-label=\{t\.name\} aria-keyshortcuts=\{t\.keys\} aria-pressed=\{t\.pressed\} aria-expanded=\{t\.open\}/);
  assert.match(nav, /e\.key === "ArrowDown" \? \(at \+ 1\) % all\.length : e\.key === "ArrowUp" \? \(at \+ all\.length - 1\) % all\.length/);
  // The parts list hangs from the column's button, by its right edge.
  assert.match(tools, /<Popover button='\[data-stage-tool="geometry"\]' end label="The model's parts"/);
  assert.match(read("src/features/table/Popover.tsx"), /Math\.min\(end \? at\.right - el\.offsetWidth : at\.left, window\.innerWidth - el\.offsetWidth - 12\)/);
});

test("out of sight the tools leave one way back, and their keys still act", () => {
  assert.match(tools, /if \(p\.clean\)\n\s+return \(/);
  assert.match(tools, /<button type="button" data-stage-tool="tools-back" title="Bring the stage's tools back \(H or Escape on the stage\)" onClick=\{\(\) => hide\(false\)\}/);
  assert.match(tools, /if \(p\.clean && e\.key === "Escape"\) return void \(took\(\), hide\(false\)\);/);
  assert.match(tools, /if \(nav\?\.kind === "hide"\) return void \(took\(\), hide\(!p\.clean\)\);/);
  // R and B bring the tools back and act.
  assert.match(tools, /return void \(p\.setClean\(false\), turn\(!turntable\)\);/);
  assert.match(tools, /return void \(p\.setClean\(false\), setTurntable\(false\), toggle\("views"\)\);/);
  // The keyboard stays on the stage when the button that had it goes.
  assert.match(tools, /const toStage = \(from: Element \| null\) => from\?\.closest<HTMLElement>\("\[data-stage-keys\]"\)\?\.focus\(\{ preventScroll: true \}\);/);
  assert.match(tools, /const hide = \(on: boolean\) => \(setOpen\(null\), p\.point\(null\), setTurntable\(false\), setMode\(null\), setLabels\(false\), p\.setClean\(on\), back\(\)\);/);
  // The stage is a Tab stop with a name: the arrows that go round the model have no button.
  assert.match(stage, /tabIndex=\{tools \? 0 : undefined\} role=\{tools \? "group" : undefined\}\n\s+aria-label=\{tools \? "The model in 3D\. /);
  // The stage hides its own hint with them, and another row has the tools again.
  assert.match(stage, /\{meshes\.length > 0 && !bare && !equip && !clean && <span /);
  assert.match(stage, /useEffect\(\(\) => setClean\(false\), \[index\]\);/);
  // A held key does not flicker the tools or the turntable; the arrows repeat.
  assert.match(tools, /const nav = e\.repeat && !e\.key\.startsWith\("Arrow"\) \? null : navKey\(e\.key, e\.shiftKey\);/);
});
