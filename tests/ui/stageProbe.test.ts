// The stage's ruler, surface probe and detail lens (Direction D v31). Their rules are run; what reaches React and
// three.js is read as source and checked in the app (docs/REDESIGN.md, "The stage's ruler, probe and lens").
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { alphaAt, lensCrop, texelAt } from "../../src/components/stagePick.ts";
import { navKey } from "../../src/features/record/navRules.ts";
import { aimMoved, arrowStep, distanceOf, dockOf, framedZoom, labelAt, leaderOf, LENS_FACTORS, LENS_FIRST, lensFlips, measured, opticHigh, pinAt, probeSays, probeWaits, readoutWide, rulerSays } from "../../src/features/record/probeRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const view = read("src/components/ModelViewport.tsx");
const pick = read("src/components/stagePick.ts");
const tools = read("src/features/record/StageTools.tsx");
const probe = read("src/features/record/StageProbe.tsx");
const stage = read("src/features/record/RecordStage.tsx");

test("the ruler says how far two points are apart in the model's own units, to three places", () => {
  assert.equal(distanceOf([0, 0, 0], [3, 4, 0]), 5);
  assert.equal(measured([0, 0, 0], [3, 4, 0]), "5.000 u");
  assert.equal(measured([1, 1, 1], [1, 1, 1.5136]), "0.514 u");
  assert.deepEqual([rulerSays(0, false), rulerSays(1, false), rulerSays(2, false)], ["Pick first point", "Pick second point", "Measured"]);
  assert.equal(rulerSays(0, true), "Choose a point on the model");
  assert.equal(rulerSays(1, true), "Choose a point on the model");
  assert.equal(rulerSays(2, true), "Measured", "with both points a press beside the model changes nothing");
});

test("the ruler's number stands over the middle of its line and never leaves the stage", () => {
  assert.deepEqual(labelAt({ x: 100, y: 100 }, { x: 300, y: 200 }, 800, 600), { x: 200, y: 133 });
  assert.deepEqual(labelAt({ x: 0, y: 0 }, { x: 10, y: 10 }, 800, 600), { x: 39, y: 17 });
  assert.deepEqual(labelAt({ x: 790, y: 590 }, { x: 800, y: 600 }, 800, 600), { x: 761, y: 578 });
  assert.deepEqual(labelAt({ x: 10, y: 10 }, { x: 20, y: 20 }, 60, 20), { x: 39, y: 17 }, "a stage too small for the margins keeps the nearer one");
});

test("the probe's readout docks away from the point, and its leader runs to just inside it", () => {
  assert.equal(dockOf(500, 1000), "left");
  assert.equal(dockOf(480, 1000), "right");
  assert.equal(readoutWide(762), 184);
  assert.equal(readoutWide(200), 134);
  assert.equal(readoutWide(10), 0);
  assert.deepEqual(leaderOf({ x: 381, y: 134 }, 762, 448, "left"), [{ x: 381, y: 134 }, { x: 286.5, y: 138 }, { x: 192, y: 138 }]);
  assert.deepEqual(leaderOf({ x: 100, y: 300 }, 762, 448, "right"), [{ x: 100, y: 300 }, { x: 313, y: 138 }, { x: 526, y: 138 }]);
  assert.equal(leaderOf({ x: 100, y: 100 }, 762, 300, "left")![2].y, 112, "a low stage has the readout's line higher");
  assert.equal(leaderOf({ x: 100, y: 100 }, 450, 448, "left"), null, "a narrow stage has no leader");
});

test("the lens shows 2, 4 or 8 times, opens at 4, steps aside from its point and fits a low stage", () => {
  assert.deepEqual([...LENS_FACTORS], [2, 4, 8]);
  assert.equal(LENS_FIRST, 4);
  assert.equal(lensFlips({ x: 100, y: 100 }, 257, 229), true);
  assert.equal(lensFlips({ x: 285, y: 100 }, 257, 229), false);
  assert.equal(lensFlips({ x: 100, y: 355 }, 257, 229), false);
  assert.equal(opticHigh(762, 448), 229);
  assert.equal(opticHigh(1400, 900), 285, "never over 285");
  assert.equal(opticHigh(300, 900), 100, "never under 100 where there is room");
  assert.equal(opticHigh(445, 188), 64, "a low stage: what is left under its top and bars");
  assert.equal(opticHigh(445, 120), 47, "and never under 47");
  assert.deepEqual(pinAt({ x: 0, y: 500 }, 762, 448), { x: 23.5, y: 424.5 });
  assert.deepEqual(pinAt({ x: 300, y: 200 }, 762, 448), { x: 300, y: 200 });
  assert.equal(framedZoom(100, 4, 400), 400);
  assert.equal(framedZoom(50, 2, 400), 100);
  assert.equal(framedZoom(300, 8, 400), 400, "never nearer than the stage goes");
});

test("a texture's colour at a place is its own texel, rows from the top, and the texture repeats", () => {
  // Two by two: red, green / blue, white.
  const rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
  assert.equal(texelAt(rgba, 2, 2, 0.1, 0.1), "#FF0000");
  assert.equal(texelAt(rgba, 2, 2, 0.9, 0.1), "#00FF00");
  assert.equal(texelAt(rgba, 2, 2, 0.1, 0.9), "#0000FF");
  assert.equal(texelAt(rgba, 2, 2, 0.9, 0.9), "#FFFFFF");
  assert.equal(texelAt(rgba, 2, 2, 1.1, -0.9), "#FF0000", "past an edge it comes round");
  assert.equal(texelAt(rgba, 2, 2, 1, 1), "#FF0000");
  assert.equal(texelAt(rgba, 2, 2, Number.NaN, 0), null);
  assert.equal(texelAt(rgba, 3, 2, 0, 0), null, "fewer bytes than the size says: no colour is made up");
  assert.equal(texelAt([], 0, 0, 0, 0), null);
});

test("the lens takes the middle of the picture one pixel for one, or all of a picture smaller than it", () => {
  assert.deepEqual(lensCrop(762, 448, 257, 229), { x: 252.5, y: 109.5, w: 257, h: 229 });
  assert.deepEqual(lensCrop(200, 100, 400, 100), { x: 0, y: 25, w: 200, h: 50 }, "the lens's own shape is kept");
  assert.equal(lensCrop(0, 100, 10, 10), null);
  assert.equal(lensCrop(100, 100, 0, 10), null);
});

test("Z, P and M take up the lens, the probe and the ruler; one tool at a time", () => {
  assert.deepEqual(navKey("z", false), { kind: "tool", tool: "lens" });
  assert.deepEqual(navKey("P", false), { kind: "tool", tool: "probe" });
  assert.deepEqual(navKey("m", false), { kind: "tool", tool: "ruler" });
  assert.equal(navKey("z", true), null);
  assert.equal(navKey("constructor", false), null, "a key is looked up among the tools' own keys only");
  // Taking one up closes a list and the turntable, stops the turning and brings hidden tools back; the keyboard is the stage's.
  assert.match(tools, /const use = \(tool: StageTool \| null, at: StagePick \| null = null\) => \(setOpen\(null\), p\.point\(null\), setTurntable\(false\), tool && \(p\.setClean\(false\), setLabels\(false\), view\(\)\?\.spin\(false\)\), setFrom\(at\), setMode\(tool\), back\(\)\);/);
  assert.match(tools, /if \(nav\.kind === "tool"\) return void use\(mode === nav\.tool \? null : nav\.tool\);/);
  assert.match(tools, /if \(mode && e\.key === "Escape"\) return void \(took\(\), use\(null\)\);/);
  // A list, the turntable, the tools out of sight and another model each put the tool down.
  assert.match(tools, /const toggle = \(which: Exclude<Open, null>\) => \(p\.point\(null\), setMode\(null\), setLabels\(false\), setOpen\(/);
  assert.match(tools, /on && \(view\(\)\?\.spin\(false\), setMode\(null\), setLabels\(false\)\), setTurntable\(on\)/);
  assert.match(tools, /setTurntable\(false\), setMode\(null\), setLabels\(false\), p\.setClean\(on\), back\(\)\);/);
  assert.match(tools, /setMode\(null\); \/\/ its points were on the other model/);
  // Each has its button in the column, with its key; the ruler too (the reference has it by key alone).
  const rail = tools.slice(tools.indexOf("const rail: RailTool[] = ["), tools.indexOf("];", tools.indexOf("const rail: RailTool[] = [")));
  assert.deepEqual([...rail.matchAll(/\{ id: "([a-z-]+)"/g)].map((m) => m[1]), ["geometry", "lens", "probe", "explode", "ruler", "surface", "hide"]);
  for (const [id, key] of [["lens", "Z"], ["probe", "P"], ["ruler", "M"]]) assert.match(rail, new RegExp(`id: "${id}", [^\\n]*keys: "${key}", pressed: mode === "${id}", off: p\\.zoom === null \\? NOTHING : null`), id);
});

test("a press on the stage's picture that is no drag goes to the tool that waits for a point", () => {
  assert.match(view, /if \(was && was\.id === e\.pointerId && Math\.hypot\(e\.clientX - was\.x, e\.clientY - was\.y\) < PRESS_SLACK\)\n\s+pressTaken\.current = \[pressTaken\.current\[1\], pressTold\.current\?\.\(\{ x: e\.clientX, y: e\.clientY, shift: e\.shiftKey, alt: e\.altKey \}\) === true\];/);
  // Two presses for a tool, one soon after the other, are no double click that frames the model.
  assert.match(stage, /onPress=\{tools \? \(at\) => \(pressed\.current \? \(pressed\.current\(at\), true\) : false\) : undefined\}/);
  // Whichever of the two presses the tool took, and however slow the system's double click is set.
  assert.match(view, /onDoubleClick=\{\(\) => !pressTaken\.current\.some\(Boolean\) && \(fit\(\), setTurning\(!still && mayTurn\(\)\)\)\}/);
  assert.match(view, /pressed = e\.button === 0 && e\.isPrimary \? \{ id: e\.pointerId, x: e\.clientX, y: e\.clientY \} : null;/);
  // A tool takes the presses only while it waits, and gives back only what is its own.
  assert.match(probe, /return \(\) => void \(press\.current === mine && \(press\.current = null\)\);/);
  assert.match(probe, /usePress\(press, points\.length >= 2 \? null : take\);/);
  assert.match(probe, /usePress\(press, hit \? null : take\);/);
  assert.match(probe, /if \(at\.shift \|\| at\.alt\) return;/);
  assert.match(probe, /setMissed\(!found\); \/\/ a press beside the model reads nothing, and says so\n\s+if \(found\) setHit\(found\);/);
  // The stage shows a crosshair while a point is waited for, and its own cursor after.
  assert.match(probe, /stage\.style\.cursor = "crosshair";\n\s+return \(\) => void \(stage\.style\.cursor = ""\);/);
});

test("points are kept in the model's own space, among the parts that are drawn", () => {
  assert.match(pick, /ray\.intersectObjects\(s\.root\.children\.filter\(\(o\) => o\.visible\), false\)/, "a hidden part is not hit");
  assert.match(pick, /const own = \(v: THREE\.Vector3\) => s\.root\.worldToLocal\(v\)\.toArray\(\) as V3;/);
  assert.match(pick, /const p = s\.root\.localToWorld\(new THREE\.Vector3\(\.\.\.at\)\)\.project\(s\.camera\);/);
  assert.match(pick, /colour: uv && image\?\.data \? texelAt\(image\.data, image\.width, image\.height, uv\[0\], uv\[1\]\) : null,/);
  // The lens's picture is taken before the view's own, in the same turn: the view is never left showing the lens's.
  assert.match(view, /if \(state\.lens\) drawLens\(state, state\.lens\.to, \(state\.lens\.spot && spotAt\(state, state\.lens\.spot\)\?\.at\) \|\| state\.lens\.at, state\.lens\.factor\);\n\s+renderer\.render\(scene, camera\);/);
  // A place of the surface is a part, a triangle and where in it: a motion moves the corners, and the place with them.
  assert.match(pick, /const weights = THREE\.Triangle\.getBarycoord\(hit\.point, a, b, c, new THREE\.Vector3\(\)\);/);
  assert.match(pick, /corners\.forEach\(\(c, k\) => at\.addScaledVector\(c, spot\.weights\[k\]!\)\);/);
  assert.match(pick, /if \(!mesh \|\| !mesh\.visible\) return null;/);
  assert.match(probe, /const now = points\.map\(\(p\) => view\.spot\(p\)\?\.at \?\? p\.at\);/);
  assert.match(probe, /const now = view\.spot\(hit\) \?\? hit; \/\/ where a motion has the triangle now/);
  assert.match(probe, /const to = view\.place\(\(aim\.spot && view\.spot\(aim\.spot\)\?\.at\) \|\| aim\.at\);/);
  // A point behind the eye has no place in the picture: nothing is drawn for it.
  assert.match(pick, /const front = world\.clone\(\)\.applyMatrix4\(s\.camera\.matrixWorldInverse\)\.z < -s\.camera\.near;/);
  assert.match(probe, /\.map\(\(p\) => \(p\?\.front \? \{ x: p\.x - box\.left, y: p\.y - box\.top \} : null\)\);/);
  assert.match(probe, /return to\?\.front \? \{ x: to\.x - box\.left, y: to\.y - box\.top \} : null;/);
  // A view made anew after the graphics card took it draws the lens again.
  assert.match(view, /lensAsked\.current = lens;\n\s+const c = ctx\.current;/);
  assert.match(view, /dirty: true, lens: lensAsked\.current, glide: null \};/);
  assert.match(pick, /s\.camera\.setViewOffset\(w, h, [^\n]+\);\n\s+s\.renderer\.render\(s\.scene, s\.camera\);\n\s+s\.camera\.clearViewOffset\(\);/);
  assert.match(probe, /return \(\) => \(sized\.disconnect\(\), look\.view\.current\?\.setLens\(null\)\);/, "a closed lens is no longer drawn");
});

test("the camera glides to a framed detail, at once when less motion is asked for, and a hand on the stage stops it", () => {
  assert.match(view, /const GLIDE_MS = 235;/);
  assert.match(view, /const k = t \* t \* \(3 - 2 \* t\);/);
  assert.match(view, /if \(lessMotion\(\)\) \{\n\s+c\.glide = null;/);
  assert.match(view, /state\.glide = null; \/\/ the hand has the camera/);
  // So does the wheel, and anything that sends the camera elsewhere: a fit, a zoom, a saved view, an arrow.
  assert.match(view, /const wheeled = \(\) => void \(state\.glide = null\);\n\s+renderer\.domElement\.addEventListener\("wheel", wheeled, \{ passive: true \}\);/);
  assert.match(view, /renderer\.domElement\.removeEventListener\("wheel", wheeled\);/);
  assert.ok([...view.matchAll(/\bc\.glide = null;/g)].length >= 5, "fit, zoomTo, setCamera, nudge and the glide with less motion");
  assert.match(tools, /frame=\{\(at, factor\) => \(view\(\)\?\.aimAt\(at, framedZoom\(p\.zoom \?\? 100, factor, ZOOMS\[ZOOMS\.length - 1\]!\)\), use\(null\)\)\}/);
  assert.match(tools, /mode === "lens" && setMode\(null\)\); \/\/ the lens was of the view before/);
});

test("the three say what they are and what they found to a screen reader, and close with Escape", () => {
  for (const name of ["Ruler", "Surface probe", "Detail lens"]) assert.match(probe, new RegExp(`role="group" aria-label="${name}"`), name);
  // The ruler says its number once, with "Measured"; the probe has one place that is there before and after a reading.
  assert.match(probe, /<span role="status" className="truncate">\{says\}\{points\.length === 2 && <span className="sr-only">: \{said\}<\/span>\}<\/span>/);
  // Said as the model stood when the second point was taken: the first is found again where a motion has it.
  assert.match(probe, /if \(first\) setSaid\(measured\(view\?\.spot\(first\)\?\.at \?\? first\.at, hit\.at\)\);/);
  assert.match(probe, /<span role="status" className="sr-only">\{hit \? probeSays\(partName\(parts, hit\.part\), hit\.colour, hit\.triangle\) : probeWaits\(missed\)\}<\/span>/);
  // A press beside the model reads nothing and says so, as the ruler does.
  assert.equal(probeWaits(false), "Pick a surface");
  assert.equal(probeWaits(true), "Choose a point on the model");
  assert.match(probe, /setMissed\(!found\);/);
  // The readout keeps its side unless the point goes well across the middle: a motion moves no buttons from under the pointer.
  assert.equal(dockOf(400, 800), "left");
  assert.equal(dockOf(380, 800), "right");
  assert.equal(dockOf(380, 800, "left"), "left", "kept: not yet under 43 %");
  assert.equal(dockOf(340, 800, "left"), "right");
  assert.equal(dockOf(410, 800, "right"), "right", "kept: not yet over 53 %");
  assert.equal(dockOf(430, 800, "right"), "left");
  assert.match(probe, /side = dockOf\(point\.x, box\.width, side\);/);
  assert.equal(probeSays("Blade", "#8C8B84", 210), "Blade: texture colour #8C8B84, triangle 211");
  assert.equal(probeSays("Blade", null, 0), "Blade: no texture colour here, triangle 1");
  assert.match(probe, /aria-label="Drag focus point"/);
  assert.match(probe, /<canvas ref=\{optic\} role="img" aria-label=\{`The model round the focus point, \$\{factor\} times as large`\}/);
  assert.match(probe, /\{!seen && <span className="absolute inset-0 grid place-items-center bg-bg-0 text-text-2">Off screen<\/span>\}/);
  assert.equal([...probe.matchAll(/onKeyDown=\{escapes\(close\)\}/g)].length, 4, "the ruler's bar, the probe's two and the lens");
  // What the probe reads: the part, the texture's own colour, the triangle counted from 1, the place on the texture.
  assert.match(probe, /\{row\("Triangle", String\(hit\.triangle \+ 1\)\)\}/);
  assert.match(probe, /\{hit\.uv && row\("UV", `\$\{hit\.uv\[0\]\.toFixed\(3\)\}, \$\{hit\.uv\[1\]\.toFixed\(3\)\}`\)\}/);
  assert.match(probe, /\{hit\.texture && row\("Texture", `\$\{hit\.texture\[0\]\} × \$\{hit\.texture\[1\]\}`\)\}/);
  // Isolate shows that part alone, whole, and ends the probe.
  // It is framed once the view has hidden the others: framed at once, the camera would fit what was shown before.
  assert.match(tools, /const alone = \(part: number\) => \(\(fitNext\.current = true\), p\.setHidden\(new Set\(p\.parts\.map\(\(_, i\) => i\)\.filter\(\(i\) => i !== part\)\)\), setSide\("front"\)\);/);
  assert.match(tools, /isolate=\{\(part\) => \(alone\(part\), use\(null\)\)\}/);
  assert.match(tools, /if \(fitNext\.current\) \(\(fitNext\.current = false\), p\.fit\(\)\);\n[^\n]*\n\s+\}, \[p\.hidden\]\);/);
  assert.ok(stage.indexOf("<ModelViewport stage") < stage.indexOf("<StageTools"), "the view's effects run before the tools'");
});

test("the ruler and the probe take a point from the keyboard: a mark the arrows move, Enter takes the place under it", () => {
  assert.deepEqual(arrowStep("ArrowLeft", false), [-1, 0]);
  assert.deepEqual(arrowStep("ArrowDown", true), [0, 10]);
  assert.deepEqual(arrowStep("ArrowUp", false), [0, -1]);
  assert.deepEqual(arrowStep("ArrowRight", true), [10, 0]);
  assert.equal(arrowStep("Enter", false), null);
  // Never nearer than 8 to the stage's edge; a stage with no size keeps it in the middle.
  assert.deepEqual(aimMoved([0, 0], [10, 0], 762, 448), [10, 0]);
  assert.deepEqual(aimMoved([370, 0], [10, 0], 762, 448), [373, 0]);
  assert.deepEqual(aimMoved([0, -215], [0, -10], 762, 448), [0, -216]);
  assert.deepEqual(aimMoved([5, 5], [1, 1], 0, 0), [0, 0]);
  // Shown only while it has the keyboard; the pointer goes through it to the model.
  assert.match(probe, /data-stage-aim aria-label=\{`\$\{says\}\. The arrows move this mark over the model, 10 with Shift; Enter takes the place under it`\}/);
  assert.match(probe, /className="pointer-events-none absolute z-\[3\] [^"]* opacity-0 focus-visible:opacity-100"/);
  assert.match(probe, /take\(\{ x: box\.left \+ box\.width \/ 2, y: box\.top \+ box\.height \/ 2, shift: false, alt: false \}\);/);
  assert.match(probe, /\{points\.length < 2 && <Aim says=\{says\} take=\{take\} close=\{close\} \/>\}/);
  assert.match(probe, /\{!hit && <Aim says=\{probeWaits\(missed\)\} take=\{take\} close=\{close\} \/>\}/);
  // It stays on the stage whatever size the stage is given later.
  assert.match(probe, /left: `clamp\(8px, calc\(50% \+ \$\{by\[0\]\}px\), calc\(100% - 8px\)\)`/);
  // The lens's pin: never off the stage, taken hold of where it is pressed, and the arrows step from where it is drawn.
  assert.match(probe, /if \(box\) \(x = Math\.min\(box\.right - 8, Math\.max\(box\.left \+ 8, x\)\)\), \(y = Math\.min\(box\.bottom - 8, Math\.max\(box\.top \+ 8, y\)\)\);/);
  assert.match(probe, /drag\.current = \{ x: e\.clientX - from\.x, y: e\.clientY - from\.y \};/);
  assert.match(probe, /onPointerMove=\{\(e\) => drag\.current && aimAt\(e\.clientX - drag\.current\.x, e\.clientY - drag\.current\.y\)\}/);
  assert.match(probe, /const now = middleOf\(e\.currentTarget\);\n\s+aimAt\(now\.x \+ move\[0\], now\.y \+ move\[1\]\);/);
  // One Tab from the model: the tool in use stands before every other button of the stage.
  assert.ok(tools.indexOf('{mode === "ruler" && p.zoom !== null && <Ruler') < tools.indexOf('<div role="group" aria-label="View settings"'), "the tool in use is first in the stage's order");
  assert.ok(tools.indexOf('{mode === "ruler" && p.zoom !== null && <Ruler') > tools.indexOf("<span ref={here} hidden />\n      {/* The tool in use stands first"));
  // A part is named by its file, without its folders; the hint has all of it.
  assert.match(probe, /const leaf = \(name: string\) => name\.split\(\/\[\\\\\/\]\/\)\.pop\(\) \|\| name;/);
  assert.match(probe, /title=\{partName\(parts, hit\.part\)\}>\{leaf\(partName\(parts, hit\.part\)\)\}<\/strong>/);
  // A button that goes away with what it did leaves the keyboard with the stage, not with nothing.
  assert.match(probe, /if \(!document\.activeElement \|\| document\.activeElement === document\.body\) stageOf\(from\.current\)\?\.focus\(\{ preventScroll: true \}\);/);
  assert.match(probe, /useKeysKept\(over, points\.length\);/);
  assert.match(probe, /useKeysKept\(over, hit\);/);
});

test("a pick goes through where a texture is cut away, to what the picture shows there", () => {
  const rgba = [1, 2, 3, 0, 4, 5, 6, 255, 7, 8, 9, 128, 10, 11, 12, 64]; // 2 by 2
  assert.equal(alphaAt(rgba, 2, 2, 0.1, 0.1), 0);
  assert.equal(alphaAt(rgba, 2, 2, 0.6, 0.1), 1);
  assert.equal(alphaAt(rgba, 2, 2, 1.1, 0.6), 128 / 255, "the texture repeats");
  assert.equal(alphaAt(rgba, 2, 2, Number.NaN, 0), null);
  assert.equal(alphaAt(rgba.slice(0, 8), 2, 2, 0, 0), null, "a texture cut short has no texel");
  assert.match(pick, /const cut = materialOf\(h\.object\)\?\.alphaTest \?\? 0;/);
  assert.match(pick, /return \(alphaAt\(image\.data, image\.width, image\.height, h\.uv\.x, h\.uv\.y\) \?\? 1\) >= cut;/);
});

test("the lens's canvas is sized only when its size changed, so a dragged pin never shows an emptied picture", () => {
  assert.match(probe, /if \(el\.width === wide && el\.height === tall\) return;\n\s+el\.width = wide;\n\s+el\.height = tall;/);
  assert.match(probe, /return \(\) => \(sized\.disconnect\(\), look\.view\.current\?\.setLens\(null\)\);\n\s+\}, \[look\]\);/);
  assert.match(probe, /if \(el\) look\.view\.current\?\.setLens\(shown\.current \? \{ to: el, \.\.\.shown\.current \} : null\);\n\s+\}, \[look, aim, factor\]\);/);
});
