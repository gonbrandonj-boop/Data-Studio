// "Compare models" (src/features/lineup/PairPage.tsx): its rules (pairRules.ts) and the places that lead to it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { ColumnView, RowView } from "../../src/lib/api";
import {
  deltaSaid, differentSaid, differing, drawnAt, fillOf, isPairKey, pairLines, readout, sameView, scalesOf, secondOf, shared, stripKey, ZOOM_LEAST, ZOOM_MOST, zoomStepped,
  type PairView,
} from "../../src/features/lineup/pairRules.ts";
import { menuFor, type MenuContext } from "../../src/features/table/menu.ts";
import { COMMANDS } from "../../src/features/commandRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const view = (over: Partial<PairView> = {}): PairView => ({ turn: 0, from: [0, 0, 1], zoom: 100, slide: [0, 0, 0], ...over });
const cols = (keys: string[]) => keys.map((key) => ({ key }) as ColumnView);
const row = (index: number, cells: (number | null)[]): RowView => ({ index, step: index, label: String(index), cells: cells.map((v) => ({ text: v === null ? "0" : String(v), absent: v === null })) } as unknown as RowView);

test("Fit each draws each model at its own fit; Same scale draws the smaller as much smaller as it is", () => {
  assert.deepEqual(scalesOf([4, 8], false), [1, 1]);
  assert.deepEqual(scalesOf([4, 8], true), [0.5, 1], "the larger keeps its fit");
  assert.deepEqual(scalesOf([9, 3], true), [1, 1 / 3]);
  assert.deepEqual(scalesOf([5, 5], true), [1, 1]);
  assert.deepEqual(scalesOf([null, 8], true), [1, 1], "one model alone has nothing to be measured against");
  assert.deepEqual(scalesOf([0, 8], true), [1, 1]);
  assert.deepEqual(scalesOf([Number.NaN, 8], true), [1, 1]);
});

test("the view the two share is a stage's own without its scale, and back", () => {
  const own = view({ zoom: 50, turn: 1.2 });
  assert.deepEqual(shared(own, 0.5), { ...own, zoom: 100 }, "half the size at the same shared zoom");
  assert.deepEqual(drawnAt(shared(own, 0.5), 0.5), own);
  assert.deepEqual(drawnAt(view({ zoom: 120 }), 0.25).zoom, 30);
  assert.deepEqual(shared(own, 0).zoom, 50, "a scale of nothing is a scale of one");
  assert.equal(shared(own, 0.5).turn, 1.2, "the turn, the camera's side and the slide are shared as they are");
});

test("a view given and read back is the same view; a moved one is not", () => {
  const a = view({ turn: 1, zoom: 130, from: [0.6, 0.3, 0.74], slide: [0.1, 0, -0.2] });
  assert.equal(sameView(a, { ...a }), true);
  assert.equal(sameView(a, { ...a, zoom: 130.005, turn: 1.00002 }), true, "rounding alone");
  assert.equal(sameView(a, { ...a, turn: 1 + Math.PI * 2 }), true, "a whole turn round is where it was");
  assert.equal(sameView(a, { ...a, turn: 1.01 }), false);
  assert.equal(sameView(a, { ...a, zoom: 131 }), false);
  assert.equal(sameView(a, { ...a, from: [0.6, 0.31, 0.74] }), false);
  assert.equal(sameView(a, { ...a, slide: [0.1, 0.01, -0.2] }), false);
  assert.equal(sameView(null, null), true);
  assert.equal(sameView(a, null), false);
});

test("the keys zoom by a tenth, between the reference's nearest and farthest", () => {
  assert.equal(zoomStepped(100, true), 110.00000000000001);
  assert.equal(zoomStepped(100, false), 90);
  assert.equal(zoomStepped(390, true), ZOOM_MOST);
  assert.equal(zoomStepped(46, false), ZOOM_LEAST);
  assert.equal(zoomStepped(600, true), 600, "past the far end by the wheel: plus does not pull the view back");
  assert.equal(zoomStepped(30, false), 30, "and minus does not push it forward");
  assert.equal(zoomStepped(600, false), 540);
  assert.deepEqual([ZOOM_LEAST, ZOOM_MOST], [45, 400]);
});

test("what is said of a view: whole degrees round and up, and the zoom", () => {
  assert.deepEqual(readout(view()), { yaw: 0, pitch: 0, zoom: 100 });
  assert.deepEqual(readout(view({ turn: Math.PI / 2, from: [0, 1, 1], zoom: 129.6 })), { yaw: 90, pitch: 45, zoom: 130 });
  assert.deepEqual(readout(view({ turn: -Math.PI / 6, from: [0, -1, 0] })), { yaw: -30, pitch: -90, zoom: 100 });
  assert.equal(readout(view({ turn: Math.PI * 3 })).yaw, 180, "never −180, and never more than half a turn");
  assert.equal(Object.is(readout(view({ turn: -1e-9 })).yaw, 0), true, "no −0");
  assert.equal(readout(view({ from: [0, 0, 0] })).pitch, 0, "a camera nowhere is level");
  assert.equal(readout(view({ from: [1, 0, 1] })).yaw, -45, "a drag takes the camera round: the model is seen turned the other way");
  assert.equal(readout(view({ turn: Math.PI / 4, from: [1, 0, 1] })).yaw, 0, "the model turned and the camera gone round with it: seen as at first");
});

test("the numbers both rows have, each read by its own table's columns, B less A", () => {
  const a = { row: row(1, [10, 20, 5, 0, 0, 3]), columns: cols(["required_level", "attack", "attack_spread", "defense", "resistance", "str"]) };
  // The other client's table holds its columns in another order, and has no `str`.
  const b = { row: row(2, [25, 12, 30, 0, 7]), columns: cols(["attack", "required_level", "attack_spread", "defense", "resistance"]) };
  const lines = pairLines("ITEM", a, b);
  assert.deepEqual(lines.map((l) => [l.stat.id, l.a, l.b, l.delta]), [["required_level", 10, 12, 2], ["attack", 20, 25, 5], ["attack_most", 25, 55, 30], ["resistance", 0, 7, 7]], "defense is 0 in both and left out; str is not in B's table");
  assert.equal(differing(lines), 4);
  assert.deepEqual(pairLines("ITEM", a, a).map((l) => l.delta), [0, 0, 0, 0], "a row beside itself");
  assert.equal(differing(pairLines("ITEM", a, a)), 0);
  assert.deepEqual(pairLines("ITEM", a, null), []);
  assert.deepEqual(pairLines("NPCS", a, b), [], "a list of models alone has no numbers");
  assert.deepEqual([differentSaid(0), differentSaid(1), differentSaid(7)], ["None different", "1 different", "7 different"]);
});

test("a bar by the larger of the two, and the difference in words", () => {
  const line = { stat: { id: "x", label: "X", of: () => null }, a: 50, b: 200, delta: 150 };
  assert.equal(fillOf(200, line), 100);
  assert.equal(fillOf(50, line), 25);
  assert.equal(fillOf(1, line), 2, "a number above 0 is never drawn as nothing");
  assert.equal(fillOf(0, line), 0);
  assert.equal(fillOf(-4, line), 0);
  assert.equal(fillOf(0.5, { ...line, a: 0.5, b: 0 }), 50, "under 1 the track is 1 long, as the reference's");
  assert.deepEqual([deltaSaid(3), deltaSaid(-2), deltaSaid(0), deltaSaid(108200), deltaSaid(-10820)], ["+3", "−2", "=", "+108,200", "−10,820"]);
});

test("the second row of a pair opened on one: the row compared last, else the next with a name, else a neighbour", () => {
  assert.equal(secondOf(5, 100, 40, [7, 8]), 40, "the row compared last in this table");
  assert.equal(secondOf(5, 100, 5, [7, 8]), 7, "never the row itself");
  assert.equal(secondOf(5, 100, 400, [7, 8]), 7, "nor a row the list no longer has");
  assert.equal(secondOf(5, 100, null, [5, 7]), 7);
  assert.equal(secondOf(5, 100, null, []), 6, "no named row after it: the row after");
  assert.equal(secondOf(99, 100, null, []), 98, "the last row: the one before");
  assert.equal(secondOf(0, 1, null, []), null, "one row alone");
});

test("the strip's keys: one on, one back, the first, the last, never round", () => {
  assert.equal(stripKey("ArrowRight", 2, 5), 3);
  assert.equal(stripKey("ArrowRight", 4, 5), 4);
  assert.equal(stripKey("ArrowLeft", 0, 5), 0);
  assert.equal(stripKey("ArrowLeft", -1, 5), 0, "the keyboard on none of them: the first");
  assert.equal(stripKey("Home", 3, 5), 0);
  assert.equal(stripKey("End", 1, 5), 4);
  assert.equal(stripKey("Enter", 1, 5), undefined);
  assert.equal(stripKey("End", 0, 0), undefined);
});

test("C alone opens it", () => {
  const key = { key: "c", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false };
  assert.equal(isPairKey(key), true);
  assert.equal(isPairKey({ ...key, key: "C" }), true, "Caps Lock");
  assert.deepEqual([isPairKey({ ...key, ctrlKey: true }), isPairKey({ ...key, shiftKey: true }), isPairKey({ ...key, altKey: true }), isPairKey({ ...key, repeat: true }), isPairKey({ ...key, isComposing: true }), isPairKey({ ...key, key: "v" })], [false, false, false, false, false, false], "Ctrl+C stays copy");
});

test("the ways in: the row's menu, the key on the model, the command, and the table's own handler", () => {
  const base: MenuContext = { editable: true, readOnlyReason: "", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: true, removeReason: "", oneRow: true, record: true, pick: null, model: true };
  const with_ = menuFor("row", { ...base, pair: true }).items;
  assert.deepEqual(with_.slice(-3), [{ action: "model", label: "Open model", shortcut: "F6" }, { action: "pair", label: "Compare models", shortcut: "C" }, { action: "values", label: "Compare values", shortcut: "Shift+V" }], "after Open model, in its group");
  assert.deepEqual(menuFor("cell", { ...base, pair: true }).items.slice(-2).map((i) => i.action), ["pair", "values"]);
  assert.equal(menuFor("row", base).items.some((i) => i.action === "pair"), false, "not where the rows have no model the stage draws");
  assert.equal(menuFor("range", { ...base, pair: true }).items.some((i) => i.action === "pair"), false);
  const actions = read("src/features/table/useMenuActions.ts");
  assert.match(actions, /case "pair": return askPair\(a\.info\.tableId\);/);
  assert.match(actions, /pair: a\.models && a\.info\.schemaId !== "ALT_",/, "as `stagedList`: an action is a clip");
  const command = COMMANDS.find((c) => c.id === "record.pair");
  assert.equal(command?.menu, "Tools");
  assert.match(command?.label ?? "", /^Compare models/);
  assert.match(read("src/features/commands.ts"), /"record\.pair": \(\) => \{[\s\S]*?if \(tableId !== undefined\) askPair\(tableId\);/);
  assert.match(read("src/features/table/RecordCentre.tsx"), /if \(isPairKey\(\{ \.\.\.e, isComposing: e\.nativeEvent\.isComposing \}\)\) return void \(e\.preventDefault\(\), askPair\(info\.tableId\)\);/, "on the model, where Q and Shift+E are taken");
  const pick = read("src/features/table/usePick.ts");
  assert.match(pick, /usePairAsk\(info\.tableId, \(\) => \{/);
  assert.match(pick, /if \(!head \|\| !stagedList\(info, head\)\) return a\.toast\("warn", "Compare models stands two rows with models side by side/, "a list without models says so");
  assert.match(pick, /openPair\(info\.tableId, list, \[row\.index, \.\.\.rows\.filter\(\(r\) => r !== row\.index\)\], count\)\)/, "the active row is A, another selected row B");
  assert.match(pick, /\.then\(\(opened\) => void \(opened \|\| a\.toast\("info", "This list has one row alone/);
  const ask = read("src/features/lineup/ask.ts");
  assert.match(ask, /second = secondOf\(first, count, seconds\.get\(tableId\) \?\? null, /);
  assert.match(ask, /showLineup\(\{ tableId, list, slots: \[first, second\], chosen: Math\.min\(chosen\.length, 2\), pair: true \}\);/);
});

test("the page: two stages with a handle each, read and written by the page alone", () => {
  const page = read("src/features/lineup/PairPage.tsx");
  assert.doesNotMatch(page, /api\.(?!tableView\b)\w+\(/, "the page's only call reads rows");
  assert.doesNotMatch(page, /\brun\(|tableSet|tableEdit|invoke\(/, "nothing is written");
  assert.match(page, /aria-label="Compare models" data-lineup data-pair /);
  assert.match(page, /useFocusTrap\(box, close\);/);
  assert.match(page, /const \[linked, setLinked\] = useState\(true\);/, "the reference opens linked");
  assert.match(page, /const \[same, setSame\] = useState\(false\);/, "and each model fitted to its own stage");
  assert.match(page, /const \[active, setActive\] = useState<At>\(1\);/, "a chosen row goes to B first");
  // The two cameras are the hook's (usePairCameras.ts); the page says how they stand and names each side's row.
  const cams = read("src/features/lineup/usePairCameras.ts");
  assert.match(page, /= usePairCameras\(box, \{ linked, same, active, sideKey: \(i\) => sideKey\(sidesNow\.current\[i\]\) \}\);/);
  assert.match(page, /const link = \(on: boolean\) => \(setLinked\(on\), relink\(on\)\);/);
  assert.match(page, /const scaleAs = \(to: boolean\) => \(setSame\(to\), rescale\(to\)\);/);
  assert.doesNotMatch(cams, /\bapi\.|\brun\(|tableSet|tableEdit|invoke\(/, "the cameras read and move views: no table is read or written");
  // One view for both: a picture of one stage that the page did not give is given to the other.
  assert.match(cams, /if \(!p \|\| sameView\(p, cam\.current\.last\[i\]\)\) return;/, "a view the page gave is not passed back and forth");
  assert.match(cams, /if \(linkedNow\.current && eyes\[other\(i\)\]\.current\?\.pose\(\)\) give\(other\(i\), shared\(p, cam\.current\.scale\[i\]\)\);/);
  assert.match(cams, /const v = on \? sharedOf\(activeNow\.current\) : null;\n\s+if \(v\) give\(other\(activeNow\.current\), v\);/, "linking takes the side in use as the view of both");
  assert.match(cams, /const kept = c\.want\[i\]\?\.of === keyNow\.current\(i\) \? c\.want\[i\]!\.view : null;/, "a swapped row keeps its view, and no other row takes it");
  assert.match(cams, /cam\.current\.want = \[views\[1\] \? \{ view: views\[1\], of: keys\[1\] \} : null, views\[0\] \? \{ view: views\[0\], of: keys\[0\] \} : null\];/, "each view is kept under the name of the row it goes with");
  assert.match(page, /swapViews\(\[sideKey\(a\), sideKey\(b\)\]\);/);
  assert.match(page, /const put = \(i: At, row: number\) => \{\n\s+const s = sidesNow\.current\[i\];\n\s+forget\(i\);/, "a row the user chose takes no view kept for a swap");
  assert.match(page, /setSides\(\[b, a\]\);\n\s+setActive\(\(x\) => other\(x\)\);/, "a swap takes the rows, their views and the side in use");
  assert.match(page, /still: true, eye: eyeA, backdrop: "var\(--pair-stage-a\)", onDraw: \(\) => drawn\(0\), onModel: \(\) => modelCame\(0\)/);
  assert.match(page, /still: true, eye: eyeB, backdrop: "var\(--pair-stage-b\)", onDraw: \(\) => drawn\(1\), onModel: \(\) => modelCame\(1\)/);
  assert.match(page, /<RecordStage tableId=\{sides\[i\]\.tableId\} list=\{sides\[i\]\.list\} index=\{sides\[i\]\.index\} edits=\{NO_EDITS\}/, "a stage is not made anew for another row: its picture is");
  // A side from another client, and what a row of another table is never drawn from.
  assert.match(page, /got\[i\] && got\[i\]!\.of === sideKey\(s\) \? got\[i\]! : null/);
  assert.match(page, /<select aria-label=\{`Client for \$\{LETTER\[i\]\}`\} value=\{info\.archiveId\} onChange=\{\(e\) => fromClient\(i, Number\(e\.target\.value\)\)\}/);
  // The strip: Enter in the search loads the first, Escape takes the words first, a card is dragged with the pointer.
  // The cards are the ones read for this list and these words; Enter before its answer loads the first row when it comes.
  assert.match(page, /const offered = read && read\.of === offerKey \? read : null;/);
  assert.match(page, /if \(e\.key === "Enter"\) return void \(e\.preventDefault\(\), offered \? offered\.rows\[0\] && put\(active, offered\.rows\[0\]\.index\) : \(entered\.current = offerKey\)\);/);
  assert.match(page, /if \(entered\.current === offerKey && rows\[0\]\) put\(activeNow\.current, rows\[0\]\.index\);/);
  // An answer that took its time is dropped where its side has been given another row since.
  assert.match(page, /const mine = \(asked\.current\[i\] \+= 1\);[\s\S]*?if \(asked\.current\[i\] !== mine\) return;/);
  // One stop for Tab in the strip; a double press on a model is the page's own reset, which keeps the scale.
  assert.match(page, /tabIndex=\{r\.index === stop \? 0 : -1\} onFocus=\{\(\) => setCard\(r\.index\)\}/);
  assert.match(page, /onDoubleClick=\{\(\) => reset\(i\)\}/);
  assert.match(page, /if \(!\(e\.buttons & 1\)\) return void \(\(press\.current = null\), setDrag\(null\)\);/);
  assert.match(page, /if \(e\.key === "Escape" && typed !== ""\) \(e\.stopPropagation\(\), e\.nativeEvent\.stopImmediatePropagation\(\), setTyped\(""\)\);/);
  assert.match(page, /onPointerDown=\{\(e\) => onCardDown\(e, r\.index, name\)\} onPointerMove=\{onCardMove\} onPointerUp=\{\(e\) => onCardUp\(e\)\} onPointerCancel=\{\(e\) => onCardUp\(e, true\)\}/, "pointer events: the window's file drop has the browser's own drag");
  assert.doesNotMatch(page, /draggable|onDragStart|onDrop=/);
  assert.match(page, /onClick=\{\(\) => dragged\.current \|\| put\(active, r\.index\)\}/, "the press that ends a drag loads nothing");
  // The keys of a model: the arrows by 5°, with Shift 15°; minus and plus by a tenth; 0 as a fit.
  assert.match(cams, /const STEP = \(5 \* Math\.PI\) \/ 180, STEP_FAR = \(15 \* Math\.PI\) \/ 180;/);
  assert.match(cams, /if \(e\.key === "0"\) return void \(e\.preventDefault\(\), reset\(i\)\);/);
  assert.match(cams, /eye\?\.zoomTo\(zoomStepped\(now\.zoom, e\.key !== "-"\) \* cam\.current\.scale\[i\]\)/, "the zoom the two share, drawn at this stage's scale");
  assert.match(page, /onKeyDown=\{\(e\) => onPaneKey\(e, i\)\}/);
  assert.match(page, /onPointerDown=\{\(\) => \(setActive\(i\), hold\(i\)\)\} onPointerUp=\{\(\) => hold\(null\)\} onPointerCancel=\{\(\) => hold\(null\)\}/, "the turn is said while the pointer is down on a model");
  const side = read("src/features/lineup/pairSide.ts");
  assert.match(side, /const \{ info \} = await openTableBehind\(archiveId, entryFor\(found, language\(\)\)\);/, "the other client's table opens behind what is in front");
  assert.match(side, /api\.tableView\(info\.tableId, info\.mainPath, 0, 1, `\$\{id\.field\}=\$\{key\.key\}`, \[\]\)/, "the same record by its number");
  assert.doesNotMatch(side, /tableSet|tableEdit|\brun\(/);
});

test("the stage and the view give the page what it needs, and nothing changes for the others", () => {
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /const view = bare\?\.eye \?\? ownView;/, "the page's own handle on the view");
  assert.match(stage, /onDraw=\{tools \? \(\) => told\.current\.forEach\(\(f\) => f\(\)\) : bare\?\.onDraw\}/);
  assert.match(stage, /background: bare\?\.backdrop \? bare\.backdrop : glow \?/);
  const port = read("src/components/ModelViewport.tsx");
  assert.match(port, /export interface StagePose \{ turn: number; from: V3; zoom: number; slide: V3; reach: number \}/);
  assert.match(port, /pose: \(\) => StagePose \| null;/);
  assert.match(port, /setPose: \(to: Omit<StagePose, "reach">\) => void;/);
  const css = read("src/styles/studio.css");
  assert.match(css, /\.pair-page \{\n\s+--pair-a: #71b7ff;\n\s+--pair-b: #5cdec6;/, "the reference's two colours");
  assert.match(css, /\.light \.pair-page \{\n\s+--pair-a: #1765bf;\n\s+--pair-b: #04776b;/);
});
