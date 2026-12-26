// The labels of a model's parts on the stage (Direction D v31's "Label model parts", studio18.jsx:1-112): which
// parts get one, where each stands, its line, its keys, and how the stage's tools turn them on and off.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { isLabelKey, isSmall, labelLine, labelMeasures, labelName, labelsSay, labelStep, layLabels, RELAY } from "../../src/features/record/partLabelRules.ts";
import { CLOSE_UP_FIRST, CLOSE_UPS, partShown, partStep } from "../../src/features/record/partStore.ts";

const slim = (labels: ReturnType<typeof layLabels>) => labels.map((l) => [l.part, l.side, l.left, l.top]);

test("a label's measures are the reference's, smaller on a small stage", () => {
  assert.equal(isSmall(900, 600), false);
  assert.equal(isSmall(559, 600), true);
  assert.equal(isSmall(900, 389), true);
  assert.deepEqual(labelMeasures(900, 600), { small: false, wide: 150, high: 48, most: 6, apart: 46, gap: 62, top: 92, bottom: 496, left: 16, right: 60 });
  assert.deepEqual(labelMeasures(500, 300), { small: true, wide: 132, high: 30, most: 4, apart: 31, gap: 38, top: 73, bottom: 199, left: 16, right: 52 });
  assert.equal(labelMeasures(400, 300).wide, 89, "a narrow stage: the reference's small label");
  // A part is named by its file, without folders and ending: a label 89 wide cut "humf_hair001.3DC" to "humf_h".
  assert.equal(labelName("Character\\Human\\humf_hair001.3DC", 5), "humf_hair001");
  assert.equal(labelName("01011.3DO", 0), "01011");
  assert.equal(labelName("", 2), "Part 3");
  assert.equal(labelName("a.b/blade", 0), "blade", "a dot in a folder's name is no ending");
  assert.deepEqual(RELAY, { rest: 85, most: 600 });
});

test("each part stands in the column of its side, level with its place, in the places' order", () => {
  const laid = layLabels([{ part: 0, x: 300, y: 100 }, { part: 1, x: 600, y: 300 }, { part: 2, x: 200, y: 500 }], 900, 600);
  assert.deepEqual(slim(laid), [[0, "left", 16, 76], [2, "left", 16, 472], [1, "right", 690, 276]]);
  assert.deepEqual(laid.map((l) => [l.x, l.y]), [[300, 100], [200, 500], [600, 300]], "each line starts on its part");
  // Two places at nearly one height: the second label stands under the first.
  assert.deepEqual(slim(layLabels([{ part: 0, x: 100, y: 200 }, { part: 1, x: 160, y: 210 }], 900, 600)), [[0, "left", 16, 176], [1, "left", 16, 238]]);
  // At the bottom of the column the labels above give way, and none goes under the last row.
  assert.deepEqual(slim(layLabels([{ part: 0, x: 100, y: 480 }, { part: 1, x: 180, y: 490 }], 900, 600)), [[0, "left", 16, 410], [1, "left", 16, 472]]);
});

test("a place too near one already taken has no label, six at most are drawn, and a full column gives to the other", () => {
  // The part furthest from the middle height comes first; the two within 46 of it have none.
  assert.deepEqual(slim(layLabels([{ part: 0, x: 100, y: 300 }, { part: 1, x: 150, y: 300 }, { part: 2, x: 120, y: 310 }], 900, 600)), [[2, "left", 16, 286]]);
  const many = Array.from({ length: 8 }, (_, i) => ({ part: i, x: 80 + i * 100, y: 100 + i * 55 }));
  assert.equal(layLabels(many, 900, 600).length, 6);
  // Parts 3 and 4, nearest the middle height, are the two left out; a part chosen in the exploded view has its
  // label before any other, and of the rest the one nearest the middle (5) gives way for it.
  assert.deepEqual(layLabels(many, 900, 600).map((l) => l.part).sort(), [0, 1, 2, 5, 6, 7]);
  assert.deepEqual(layLabels(many, 900, 600, 3).map((l) => l.part).sort(), [0, 1, 2, 3, 6, 7]);
  assert.deepEqual(layLabels(many, 900, 600, 99).map((l) => l.part).sort(), [0, 1, 2, 5, 6, 7], "a part the picture does not show changes nothing");
  // A stage 400 high has four rows in a column: of six parts at the left, two stand at the right.
  const left = [100, 150, 200, 250, 300, 350].map((y, i) => ({ part: i, x: 100 + i * 60, y }));
  assert.deepEqual(slim(layLabels(left, 900, 400)), [[0, "left", 16, 76], [1, "left", 16, 138], [4, "left", 16, 210], [5, "left", 16, 272], [2, "right", 690, 176], [3, "right", 690, 238]]);
  // No room for two columns, or no part seen: no labels.
  assert.deepEqual(layLabels([{ part: 0, x: 50, y: 100 }], 200, 300), []);
  assert.deepEqual(layLabels([], 900, 600), []);
  assert.deepEqual(layLabels([{ part: 0, x: 50, y: 100 }], 900, 150), [], "a stage too low for a row");
});

test("a label's line bends level with the label, and the keys go from label to label", () => {
  assert.deepEqual(labelLine({ part: 0, side: "left", left: 16, top: 176, x: 300, y: 100 }, 129, 48), [[300, 100], [200, 200], [145, 200]]);
  assert.deepEqual(labelLine({ part: 0, side: "right", left: 711, top: 276, x: 600, y: 200 }, 129, 48), [[600, 200], [697, 300], [711, 300]]);
  assert.deepEqual(labelLine({ part: 0, side: "left", left: 16, top: 76, x: 300, y: 100 }, 129, 48), [[300, 100], [300, 100], [145, 100]], "level already: a straight line");
  assert.equal(labelStep(0, 3, "ArrowDown"), 1);
  assert.equal(labelStep(2, 3, "ArrowRight"), 0);
  assert.equal(labelStep(0, 3, "ArrowUp"), 2);
  assert.equal(labelStep(1, 3, "Home"), 0);
  assert.equal(labelStep(1, 3, "End"), 2);
  assert.equal(labelStep(-1, 3, "ArrowDown"), null, "the keyboard is on no label");
  assert.equal(labelStep(0, 3, "a"), null);
  assert.equal(isLabelKey({ key: "i", shiftKey: false }), true);
  assert.equal(isLabelKey({ key: "I", shiftKey: false }), true, "Caps Lock changes nothing");
  assert.equal(isLabelKey({ key: "i", shiftKey: true }), false);
  assert.equal(isLabelKey({ key: "i", shiftKey: false, repeat: true }), false);
  assert.equal(labelsSay(0, 3), "No part of the model is in the picture to be labelled");
  assert.equal(labelsSay(1, 1), "The model's one part is labelled");
  assert.equal(labelsSay(3, 3), "All 3 parts are labelled");
  assert.equal(labelsSay(2, 5), "2 of 5 parts are labelled: the others are hidden or behind them");
});

test("the part details show the part marked while it is labelled, and stand over the row's Properties", () => {
  const seen = [3, 0, 5].map((part) => ({ pick: { part } as never, triangles: 10 }));
  assert.equal(partShown(seen, 0), 1);
  assert.equal(partShown(seen, null), 0, "none marked: the first labelled");
  assert.equal(partShown(seen, 4), 0, "the marked part is no longer in the picture");
  assert.equal(partShown([], 4), -1);
  assert.equal(partStep(0, 3, 1), 1);
  assert.equal(partStep(2, 3, 1), 0);
  assert.equal(partStep(0, 3, -1), 2);
  assert.equal(partStep(0, 0, 1), -1);
  assert.deepEqual([...CLOSE_UPS], [1, 1.5, 2]);
  assert.equal(CLOSE_UP_FIRST, 1.5);
  // The stage writes what it labels, for the table whose row it draws, and takes it away with the labels.
  const parts = readFileSync("src/features/record/StageParts.tsx", "utf8");
  assert.match(parts, /if \(say\.details\) useParts\.setState\(\{ shown: \{ tableId: say\.details\.tableId, look, names: say\.parts, seen: labels\.map\(\(l\) => by\.get\(l\.part\)!\),/);
  assert.match(readFileSync("src/features/record/RecordStage.tsx", "utf8"), / owner=\{tableId\} /);
  const tools = readFileSync("src/features/record/StageTools.tsx", "utf8");
  assert.match(tools, /run: \(what, pick\) => \(what === "isolate" \? \(label\(false\), alone\(pick\.part\)\) : use\(what, pick\)\)/);
  // Over the Properties, which keep their state under it; a trial of a value comes first.
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /const parting = parts !== null && Boolean\(p\.docked\) && !trying;/);
  assert.match(panel, /parting && \(partsFolded \? "relative" : "relative \[&>:not\(\[data-part-details\]\)\]:invisible"\)/);
  assert.match(panel, /\{parting && parts && <PartDetails shown=\{parts\} \/>\}/);
  // The close-up is asked of the stage only when the place or the factor changes: asking makes the stage draw,
  // and a picture of the stage lays the labels again (an endless round otherwise).
  const details = readFileSync("src/features/record/PartDetails.tsx", "utf8");
  assert.match(details, /const place = part \? `\$\{part\.pick\.part\}:\$\{part\.pick\.triangle\}:\$\{factor\}` : null;/);
  assert.match(details, /\}, \[shown\.look, place, factor, folded\]\);/);
  // It ends only its own lens: "Magnify" gives the view's one lens to the stage's, a commit before this is gone.
  assert.match(details, /return \(\) => \(sized\.disconnect\(\), view\.setLens\(null, el\)\);/);
  assert.match(readFileSync("src/components/ModelViewport.tsx", "utf8"), /if \(lens === null && of && lensAsked\.current\?\.to !== of\) return;/);
  // Gone with the labels: the part a label pointed at is no longer lit (a button taken away is never left).
  assert.match(parts, /useEffect\(\(\) => \(\) => \(partsGone\(look\), void pointed\.current\?\.\(null\)\), \[look\]\);/);
});

test("a part has a label only where the picture shows it, and the stage's tools turn the labels on and off", () => {
  const pick = readFileSync("src/components/stagePick.ts", "utf8");
  // A place of the part with nothing before it: the nearest thing drawn there is the part itself.
  assert.match(pick, /const pick = pickAt\(s, box\.left \+ \(\(middle\.x \+ 1\) \/ 2\) \* box\.width, box\.top \+ \(\(1 - middle\.y\) \/ 2\) \* box\.height\);\n\s*if \(pick\?\.part !== o\.userData\.index\) continue;/);
  assert.match(pick, /const INNER: \[number, number\] = \[0\.89, 0\.8\];/);
  assert.match(pick, /if \(!\(o instanceof THREE\.Mesh\) \|\| !o\.visible \|\| typeof o\.userData\.index !== "number"\) continue;/, "a hidden part has none");
  assert.match(readFileSync("src/components/ModelViewport.tsx", "utf8"), /seen: \(\) => \(drawnNow\(\) \? seenParts\(drawnNow\(\)!\) : \[\]\),/);
  const tools = readFileSync("src/features/record/StageTools.tsx", "utf8");
  assert.match(tools, /const label = \(on: boolean\) => \(setOpen\(null\), p\.point\(null\), setTurntable\(false\), setMode\(null\), on && \(p\.setClean\(false\), view\(\)\?\.spin\(false\)\), setLabels\(on\), back\(\)\);/);
  assert.match(tools, /if \(labels && e\.key === "Escape"\) return void \(took\(\), label\(false\)\);\n\s*if \(isLabelKey\(e\) && p\.zoom !== null\) return void \(took\(\), label\(!labels\)\);/);
  assert.match(tools, /<Tool id="labels" icon=\{Tags\} name="Parts" label="Label model parts" pressed=\{labels\} off=\{p\.zoom === null \? NOTHING : null\}/);
  // A tool, a list, the turntable, hidden tools or another model take the labels away.
  for (const line of [/const hide = [^\n]*setLabels\(false\), p\.setClean\(on\)/, /const turn = [^\n]*setMode\(null\), setLabels\(false\)\)/, /const toggle = [^\n]*setMode\(null\), setLabels\(false\), setOpen/, /const use = [^\n]*p\.setClean\(false\), setLabels\(false\), view\(\)\?\.spin\(false\)/, /setLabels\(false\); \/\/ and the labels were of its parts/])
    assert.match(tools, line);
  // A label pressed: the surface menu for the place its line pointed at.
  assert.match(tools, /const to = seen\?\.place\(seen\.spot\(pick\)\?\.at \?\? pick\.at\);\n\s*if \(!box \|\| !to\) return;\n\s*setLabels\(false\);\n\s*spun\.current = false;\n\s*setSurface\(\{ x: to\.x - box\.left, y: to\.y - box\.top, hit: pick \}\);/);
  // The list of parts (show and hide) is the column's, and offers the labels too.
  assert.match(tools, /<Popover button='\[data-stage-tool="geometry"\]' end label="The model's parts"/);
  assert.match(tools, /<span className="min-w-0 flex-1">Label model parts<\/span>/);
  const parts = readFileSync("src/features/record/StageParts.tsx", "utf8");
  assert.match(parts, /timer = window\.setTimeout\(lay, Math\.max\(0, Math\.min\(RELAY\.rest, RELAY\.most - \(performance\.now\(\) - last\)\)\)\);/);
  assert.match(parts, /role="group" aria-label="Visible model parts" data-stage-parts/);
  assert.match(parts, /data-part-label=\{l\.part\} aria-haspopup=\{picked === undefined \? "menu" : undefined\} aria-pressed=\{picked === undefined \? undefined : l\.part === chosen\}/);
});
