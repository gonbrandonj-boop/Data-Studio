// The record stage's "Studio" list (how it is lit) and its "Capture" (the row's icon from the view): the rules, and
// that the stage with no choice made is lit exactly as it always was.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { AS_LIT, GAIN, gainOf, isLitAnew, litAs, STUDIOS, studioName, type LampLook } from "../../src/components/stageStudio.ts";
import { stageKey, ZOOMS, zoomStep } from "../../src/features/record/stageDisplay.ts";

const read = (path: string) => readFileSync(path, "utf8");
const DARK: LampLook & { key: string } = { key: "#ffffff", keyI: 3, rimI: 4, rim2I: 3, env: 0.85, exposure: 1.2, shadow: 0.42 };

test("the stage's own light is untouched by the choice, and each arrangement is the same lamps set another way", () => {
  assert.deepEqual(litAs(DARK, AS_LIT), DARK, "no choice made: the numbers the stage always had");
  assert.deepEqual(litAs(DARK, { light: "studio", gain: 1 }), DARK);
  const rim = litAs(DARK, { light: "rim", gain: 1 });
  assert.ok(rim.keyI < DARK.keyI && rim.rimI > DARK.rimI && rim.rim2I > DARK.rim2I && rim.env < DARK.env, "lit from behind");
  assert.equal(rim.exposure, DARK.exposure);
  const even = litAs(DARK, { light: "even", gain: 1 });
  assert.equal(even.rimI, 0);
  assert.equal(even.rim2I, 0);
  assert.equal(even.shadow, 0, "no shadow on the floor");
  assert.ok(even.env > DARK.env && even.keyI < DARK.keyI);
  assert.equal(even.key, "#ffffff", "what an arrangement does not set is kept");
  assert.deepEqual(STUDIOS.map(([k]) => k), ["studio", "rim", "even"]);
});

test("the brightness is kept inside the slider, and a value that is no number is full brightness", () => {
  assert.equal(litAs(DARK, { light: "studio", gain: 1.5 }).exposure, DARK.exposure * 1.5);
  assert.equal(litAs(DARK, { light: "studio", gain: 1.5 }).keyI, DARK.keyI, "the lamps stay: only the picture is brighter");
  assert.equal(gainOf(9), GAIN.most / 100);
  assert.equal(gainOf(0), GAIN.least / 100);
  assert.equal(gainOf(-3), GAIN.least / 100);
  assert.equal(gainOf(Number.NaN), 1);
  assert.equal(gainOf(1.2000000001), 1.2);
  assert.equal(litAs(DARK, { light: "nothing" as never, gain: 1 }).rimI, DARK.rimI, "an arrangement that is none of the three is the stage's own");
});

test("the tool says what is chosen, and is lit only when the light is not the stage's own", () => {
  assert.equal(studioName(AS_LIT), "Studio");
  assert.equal(studioName({ light: "rim", gain: 1 }), "Rim");
  assert.equal(studioName({ light: "even", gain: 1.25 }), "Even · 125 %");
  assert.equal(studioName({ light: "studio", gain: 0.5 }), "Studio · 50 %");
  assert.equal(isLitAnew(AS_LIT), false);
  assert.equal(isLitAnew({ light: "studio", gain: 1.0000001 }), false);
  assert.equal(isLitAnew({ light: "rim", gain: 1 }), true);
  assert.equal(isLitAnew({ light: "studio", gain: 0.95 }), true);
});

test("only the record view's stage is given the choice: every other viewport is lit as before", () => {
  const stage = read("src/components/stage.ts");
  assert.match(stage, /setLook: \(theme, studio = AS_LIT\) => \{\s*const l = litAs\(LOOK\[theme\], studio\);/);
  const view = read("src/components/ModelViewport.tsx");
  assert.match(view, /if \(!c\?\.light \|\| !studio\) return;/, "no choice passed: nothing is set by it");
  assert.match(view, /c\.light\?\.setLook\(theme\);/, "the theme's own look is set as it always was");
  const record = read("src/features/record/RecordStage.tsx");
  assert.match(record, /studio=\{tools \? studio : undefined\}/, "the Lineup's stages and the panel's small stage keep the stage's own light");
  assert.match(record, /let keptStudio: Studio = AS_LIT;/);
  for (const other of ["src/features/ModelViewer.tsx", "src/features/servermap/library/AssetPreview.tsx"]) assert.doesNotMatch(read(other), /studio=\{/, other);
});

test("Capture is the row's icon from the view: only where rows have an icon, asked first, and not from a model that is being tried", () => {
  const record = read("src/features/record/RecordStage.tsx");
  assert.match(record, /capture=\{tools\.icon && shown && !problem && archiveId !== undefined \? \{/);
  // On a character the view is not the item's alone, which is what its icon is made from.
  assert.match(record, /off: shown\.target\.heldBy \? ON_A_CHARACTER : edits\.length > 0 \|\| skinModel \? NOT_ITS_OWN : null,/);
  // The stage's button opens the icon capture's room; the row's icon is asked for from there (captureRules.test.ts).
  assert.match(record, /draw: \(button\) => button\(\(\) => setCapturing\(mayCapture\), !mayCapture\),/);
  assert.match(record, /<CaptureRoom key=\{`\$\{tableId\}\|\$\{JSON\.stringify\(list\)\}\|\$\{index\}`\} meshes=\{meshes\} name=\{tools\.name \?\? ""\} file=\{fileName\} archiveId=\{archiveId\}\n\s+row=\{\{ tableId, list, row: index, look: shown\.target\.look\?\.\[0\], parts: shown\.target\.parts \}\} onClose=\{\(\) => setCapturing\(false\)\}\n/);
  assert.match(read("src/features/TableEditor.tsx"), /ways=\{\{ model: pk\.openModel, icon: !!head\?\.iconField, /);
  assert.match(read("src/features/table/RecordCentre.tsx"), /tools=\{ways && \{ open: ways\.model, icon: ways\.icon, name \}\}/);
  const icon = read("src/features/legacy/IconFromModel.tsx");
  assert.match(icon, /\{button \? button\(\(\) => void ask\(\), busy\) : <IconButton icon=\{Camera\} label="Make the row's icon from this view"/, "the model editor's own button is as it was");
  assert.match(icon, /const over = \(window: boolean, dialog: ReactNode\): ReactNode => \(window \? createPortal\(dialog, document\.body\) : dialog\);/, "asked from the stage, the question is over the whole window");
  assert.match(icon, /editApi\.iconFromView\(archiveId, offer\.cell, VIEW_SIDE, offer\.picture, seen\)/, "the same one change of the sheet");
  const tools = read("src/features/record/StageTools.tsx");
  assert.match(tools, /aria-disabled=\{off \? true : undefined\}[^\n]*onClick=\{\(\) => !off && onClick\(\)\}/, "off, it keeps the keyboard and does nothing");
  assert.match(tools, /onDoubleClick=\{\(\) => p\.setStudio\(\{ \.\.\.p\.studio, gain: 1 \}\)\}/);
});

test("the zoom steps go nearer and further from wherever the wheel left the camera, and stop at the ends", () => {
  assert.equal(zoomStep(100, 1), 110);
  assert.equal(zoomStep(100, -1), 90);
  assert.equal(zoomStep(137, 1), 150, "between two steps: the next one up");
  assert.equal(zoomStep(137, -1), 125);
  assert.equal(zoomStep(400, 1), 400);
  assert.equal(zoomStep(999, 1), 400);
  assert.equal(zoomStep(25, -1), 25);
  assert.equal(zoomStep(3, -1), 25);
  assert.equal(zoomStep(Number.NaN, 1), 100);
  assert.ok(ZOOMS.includes(100));
  const view = read("src/components/ModelViewport.tsx");
  assert.match(view, /if \(!c \|\| !zoomTold\.current \|\| !\(c\.fitted > 0\)\) return;/, "a viewport nobody asked is told nothing");
  assert.match(view, /if \(!c \|\| !\(c\.fitted > 0\) \|\| !\(percent > 0\) \|\| !Number\.isFinite\(percent\)\) return;/, "a zoom that is no size moves nothing");
  assert.match(view, /handle\.current = \{\n\s+fit, face, snapshot, picture, zoomTo, camera, setCamera, axes, turn, setTurn, spin: setTurning, nudge, setLens, aimAt,\n/);
  const tools = read("src/features/record/StageTools.tsx");
  assert.match(tools, /data-stage-zoom[^\n]*onClick=\{\(\) => p\.zoomTo\(100\)\}/, "a press on the number is back to 100 %");
  assert.match(read("src/features/record/RecordStage.tsx"), /onZoom=\{tools \? setZoom : undefined\}/);
});

test("single keys act only while the stage itself has the keyboard, and never with a modifier", () => {
  assert.deepEqual(stageKey("1", 5), { kind: "side", at: 0 });
  assert.deepEqual(stageKey("5", 5), { kind: "side", at: 4 });
  assert.equal(stageKey("6", 5), null, "no sixth side");
  assert.deepEqual(stageKey("f", 5), { kind: "fit" });
  assert.deepEqual(stageKey("F", 5), { kind: "fit" });
  assert.deepEqual(stageKey("+", 5), { kind: "zoom", by: 1 });
  assert.deepEqual(stageKey("=", 5), { kind: "zoom", by: 1 }, "the same key without Shift");
  assert.deepEqual(stageKey("-", 5), { kind: "zoom", by: -1 });
  assert.deepEqual(stageKey("0", 5), { kind: "whole" });
  assert.deepEqual(stageKey("g", 5), { kind: "grid" });
  for (const other of ["a", "Enter", "Escape", " ", "ArrowLeft", "Tab", "F6", "Delete"]) assert.equal(stageKey(other, 5), null, other);
  const tools = read("src/features/record/StageTools.tsx");
  assert.match(tools, /if \(e\.defaultPrevented \|\| e\.ctrlKey \|\| e\.metaKey \|\| e\.altKey \|\| e\.nativeEvent\.isComposing\) return;/);
  assert.match(tools, /closest\("button, input, select, textarea, \[role=menu\], \[role=dialog\], \[role=slider\], \[contenteditable=true\]"\)\) return;/, "a tool, a list, a box or a scale keeps its own keys");
  assert.match(read("src/features/record/RecordStage.tsx"), /onKeyDown=\{tools \? \(e\) => keyed\.current\?\.\(e\) : undefined\}/, "only the record view's stage has them");
  assert.match(read("src/features/record/RecordStage.tsx"), /tabIndex=\{tools \? 0 : undefined\}[^\n]*\n[^\n]*\n\s*onPointerDown=\{tools \? \(e\) => !\(e\.target as HTMLElement\)\.closest\("button, input, select, textarea, \[role=menu\], \[role=dialog\]"\) && e\.currentTarget\.focus\(\{ preventScroll: true \}\) : undefined\}/, "pressed, the stage has the keyboard; and by Tab, since the arrows that go round the model have no button");
});
