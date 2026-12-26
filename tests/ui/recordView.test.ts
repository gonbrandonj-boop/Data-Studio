// The record view of a table with models (Direction D v31's document): the list as a column, the row's model on a
// centre stage, its fields beside it. It is a view's mode, kept like "tiles"; a list without models never shows it.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { DEFAULT_LAYOUT, readLayout } from "../../src/features/table/views.ts";
import { COLUMN_ROW, COLUMN_WIDTH, tileMove } from "../../src/features/table/tiles.ts";
import { factColumns, rowFacts, secondLine } from "../../src/features/table/recordRow.ts";
import { AS_DRAWN, changedOf, optionsOf } from "../../src/features/record/stageDisplay.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a view keeps the record view as its mode, and an unknown mode is the grid", () => {
  assert.equal(readLayout({ ...DEFAULT_LAYOUT, mode: "record" }).mode, "record");
  assert.equal(readLayout({ ...DEFAULT_LAYOUT, mode: "tiles" }).mode, "tiles");
  assert.equal(readLayout({ ...DEFAULT_LAYOUT, mode: "gallery" }).mode, "grid");
  assert.equal(readLayout({}).mode, "grid");
});

test("the list column has v31's measures, and its keys move by one row", () => {
  assert.equal(COLUMN_WIDTH, 275);
  assert.equal(COLUMN_ROW, 58);
  assert.equal(tileMove(4, 1, 0, 1, 10), 5);
  assert.equal(tileMove(4, -1, 0, 1, 10), 3);
  assert.equal(tileMove(9, 1, 0, 1, 10), 9, "the last row stays");
});

const col = (key: string, title?: string) => ({ key, step: key, ty: "u16", kind: "integer", editable: true, note: "", fixedLen: null, ...(title ? { title } : {}) }) as never;
const cell = (text: string, label?: string) => ({ text, kind: "integer", absent: false, editable: true, ...(label ? { label, labelState: "resolved" } : {}) }) as never;

test("a row says its own number, its kind and its level from the list's own columns", () => {
  const items = [col("type", "Type"), col("type_id", "Type ID"), col("item_id", "Item ID"), col("name", "Name"), col("level", "Level")];
  const at = factColumns(items);
  assert.deepEqual(at, { id: 2, kind: 0, level: 4 }, "Type ID is a part of the key, not the item's number");
  const sword = { index: 0, step: 0, label: "0", name: "Long Sword", cells: [cell("1", "One-handed sword"), cell("1"), cell("1001"), cell("Long Sword"), cell("70")] } as never;
  const f = rowFacts(sword, at);
  assert.deepEqual(f, { id: "1001", kind: "One-handed sword", level: "70" });
  assert.equal(secondLine(sword, f), "1001 · One-handed sword");

  const mobs = [col("mob_id", "Mob ID"), col("model", "Model"), col("level", "Level")];
  const wolf = { index: 3, step: 3, label: "3", name: "Gray Wolf", cells: [cell("12"), cell("4"), cell("9")] } as never;
  const g = rowFacts(wolf, factColumns(mobs));
  assert.deepEqual(g, { id: "12", kind: null, level: "9" });
  assert.equal(secondLine(wolf, g), "12");

  const plain = [col("a"), col("b")];
  const row = { index: 5, step: 5, label: "#6", cells: [cell("1"), cell("2")] } as never;
  const h = rowFacts(row, factColumns(plain));
  assert.deepEqual(h, { id: null, kind: null, level: null });
  assert.equal(secondLine(row, h), "#6", "a list with neither says the row's label");
});

test("the record view is offered only where rows have models, and falls back to the grid elsewhere", () => {
  const mode = read("src/features/table/useTileMode.ts");
  assert.match(mode, /const column = available && staged && mode === "record";/);
  assert.match(mode, /mode: mode === "record" && !column \? "grid" as const : mode,/);
  assert.match(mode, /tiles: column \? 1 : available && mode === "tiles" \? perRow : null,/);
  const pick = read("src/features/table/usePick.ts");
  assert.match(pick, /export function stagedList\(info: TableInfo, head: GridView \| null \| undefined\): boolean/);
  assert.match(pick, /info\.schemaId !== "ALT_"/, "an action is a clip, not a model on the stage");
  const bar = read("src/features/table/Toolbar.tsx");
  assert.match(bar, /\{p\.tileMode\.staged && <IconButton icon=\{LayoutPanelLeft\} label="Record view:/);
  assert.match(bar, /\{isList && !p\.tileMode\.column && \(/, "the Record toggle steps aside: the fields are part of the view");
});

test("the rail's Items and Monsters open their table in the record view, once; a table open already stays as left", () => {
  const go = read("src/components/frame/railGo.ts");
  assert.match(go, /const open = new Set\(Object\.keys\(useApp\.getState\(\)\.tables\)\);/);
  assert.match(go, /if \(tableId !== null && !open\.has\(String\(tableId\)\)\) askMode\(tableId, "record"\);/);
  const views = read("src/features/table/useViews.ts");
  assert.match(views, /if \(!askedMode \|\| applied !== pathId\) return;\s+setWork\(\(w\) => \(\{ \.\.\.w, mode: askedMode \}\)\);\s+useModeAsk\.setState\(\{ \[info\.tableId\]: undefined \}\);/);
  // The Tables page, Files and Quick Edit open a table as a table: nothing else asks.
  const askers = ["src/features/legacy/ClientTables.tsx", "src/features/legacy/ClientTree.tsx", "src/stores/app.ts"].filter((f) => /askMode\(/.test(read(f)));
  assert.deepEqual(askers, []);
});

test("the editor draws the list, the stage and the docked fields; the stage is drawn once", () => {
  const editor = read("src/features/TableEditor.tsx");
  assert.match(editor, /const tm = useTileMode\(views, isList, stagedList\(info, head\)\);/);
  assert.match(editor, /<TileView column=\{tm\.column\}/);
  assert.match(editor, /\{\(rp\.open \|\| tm\.column\) && inspect && \(/);
  assert.match(read("src/features/table/RecordPanel.tsx"), /\{p\.docked && <RecordCentre info=\{info\} row=\{row\} waiting=\{p\.waiting\} columns=\{columns\} list=\{p\.rows\.list\} own=\{own\} revision=\{p\.revision\} ways=\{p\.ways\} head=\{p\.head\} edited=\{saved\.state === "new" \? "new" : saved\.count\} was=\{saved\.formFields\} editor=\{p\.editor \?\? undefined\} \/>\}/);
  assert.match(editor, /stage=\{pk\.stage && !tm\.column\} docked=\{tm\.column\}/, "the panel leaves its stage to the centre");
  assert.match(editor, /openRow: \(row\) => \(tm\.column \? rp\.inspect\(\) : \(tm\.setMode\("grid"\), showRow\(row\)\)\),/);
  const panel = read("src/features/table/RecordPanel.tsx");
  assert.match(panel, /\{!p\.docked && <IconButton icon=\{X\} label="Close the record panel"/);
  assert.match(read("src/features/table/useSelection.ts"), /act\.row === null && per > 1, per, n\)/, "Home and End reach the ends of a list of one column");
  const css = read("src/styles/studio.css");
  assert.match(css, /\.record-row\[aria-selected=true\]::before \{[^}]*width: 3px;[^}]*height: 42px;/);
});

// The record view is where the rail's Items and Monsters lead, so what the full editor offers must be in reach of it:
// the editor itself by a button in the panel's head, and under an item's Description the enchant material's name.
test("the record panel reaches the full editor and the enchant material's name", async () => {
  const { namesMaterials } = await import("../../src/features/table/menu.ts");
  const item = [{ key: "name" }, { key: "description" }, { key: "record20" }];
  assert.equal(namesMaterials("Item", item), true);
  assert.equal(namesMaterials("Item", [{ key: "name" }, { key: "description" }]), false, "no enchant material in the row");
  assert.equal(namesMaterials("Monster", item), false, "only an item has an enchant material");

  const panel = read("src/features/table/RecordPanel.tsx");
  assert.match(panel, /\{p\.editor && row && tie !== "close" && \(\s*p\.docked\s*\? <IconButton icon=\{SquarePen\} data-form-editor label="Open this row's full editor:[^>]*onClick=\{p\.editor\} \/>\s*: \(\s*<Button tone="ghost" icon=\{SquarePen\}[^>]*onClick=\{p\.editor\}>\s*Open editor\s*<\/Button>/, "one press from the panel to the row's full editor, beside the record view and alone");
  assert.match(panel, /namesMaterials\(typeName, columns\)\s*\? \{ description: \{ label: "Add the enchant material's name…"/);
  assert.match(panel, /\{!here && p\.more\?\.\[c\.key\] && cell\.editable && info\.editable && tie !== "close" && \(/, "offered only where the text can be changed, on the row shown");
  assert.match(panel, /data-field-action=\{c\.key\}[^>]*onClick=\{p\.more\[c\.key\]!\.run\}/);
  // The same rule as the row's menu, and the same window: what would change is shown before anything is written.
  assert.match(read("src/features/table/useMenuActions.ts"), /materials: namesMaterials\(a\.typeName, a\.columns\),/);
  const editor = read("src/features/TableEditor.tsx");
  assert.match(editor, /editor=\{rec\.open && sel \? \(\) => rec\.open\?\.\(sel\.active\.row\) : null\}/);
  assert.match(editor, /more=\{materialNames\(head\?\.typeName \?\? "", columns, \(\) => setBatchOpen\("materials"\)\)\}/);
});

import { foldedFromKept, hasGamePreview, keptOfFolded, PREVIEW_BYTES, PREVIEW_LISTS, previewList } from "../../src/features/record/previewRules.ts";

test("the game preview under an item's model: only an item has one, it reads what the editor's tooltip reads, and only reads", () => {
  assert.equal(hasGamePreview("Item"), true);
  for (const other of ["Monster", "Skill", "ModelRecord", ""]) assert.equal(hasGamePreview(other), false, other);
  assert.deepEqual(PREVIEW_LISTS.Item, ["fixed_record"], "the item's 134-byte record, as the game reads it");
  assert.ok(PREVIEW_BYTES >= 134);
  assert.deepEqual(previewList(["items"], 7, "fixed_record"), ["items", 7, "fixed_record"]);
  // The fold is kept between runs; anything unknown is the strip open, as at the first run.
  assert.equal(foldedFromKept(keptOfFolded(true)), true);
  assert.equal(foldedFromKept(keptOfFolded(false)), false);
  assert.equal(foldedFromKept(null), false);
  assert.equal(foldedFromKept("yes"), false);

  const strip = read("src/features/record/GamePreview.tsx");
  assert.match(strip, /itemTooltip\(get\)/, "the same rules as the tooltip in the record editor");
  assert.match(strip, /cellAt\(head\.columns, row\.cells, views, path\)\?\.text/, "the open row and the saved row are read by one rule");
  assert.doesNotMatch(strip, /api\.(tableSet|tableEdit|tableApply|stage|save)|invoke\(/, "it changes nothing");
  assert.match(strip, /\[tableId, list, index, edited, p\.revision\]/, "it follows the row, every edit of the table and a file read anew");
  assert.match(strip, /role="alert"[^>]*>The preview could not be read: \{failed\}/, "a preview that could not be read says so");
  // Its name and its fold are the strip's (StageStrip.tsx), which shows it as one of its tabs.
  const tabs = read("src/features/record/StageStrip.tsx");
  assert.match(tabs, /aria-expanded=\{!folded\}/);
  assert.match(tabs, /<GamePreview info=\{info\} list=\{p\.list\} index=\{p\.row\.index\} step=\{p\.row\.step\} revision=\{p\.revision\} saved=\{saved\} pinned=\{here \? null : pin\} /);
  assert.match(read("src/features/table/RecordCentre.tsx"), /<StageStrip info=\{info\} list=\{p\.list\} row=\{row\} columns=\{p\.columns\} revision=\{p\.revision\} onShow=\{ways\?\.show\} run=\{ways\?\.run\} formed=\{hasForm\(p\.head\?\.typeName \?\? ""\)\} was=\{p\.row === row \? p\.was : undefined\} \/>/);
});

test("the head over the stage leads to the model's editor, the grid, the other clients, the links and the row's menu", () => {
  const centre = read("src/features/table/RecordCentre.tsx");
  for (const name of ["Details", "Workshop", "Grid", "Compare", "Links", "Actions"]) assert.match(centre, new RegExp(`<Way icon=\\{\\w+\\} name="${name}"`), name);
  // Details is the view itself; the others are the table's own actions, none a second implementation.
  assert.match(centre, /name="Details" chosen/);
  assert.match(centre, /name="Workshop"[^\n]*onClick=\{ways\.model\}/);
  assert.match(centre, /name="Grid"[^\n]*onClick=\{ways\.grid\}/);
  assert.match(centre, /name="Compare"[^\n]*usesOfRow\(info\.tableId, list, row\.index, "compare"\)/);
  assert.match(centre, /name="Links"[^\n]*usesOfRow\(info\.tableId, list, row\.index\)/);
  assert.match(centre, /name="Actions" bare[^\n]*onClick=\{ways\.menu\}/);
  // Compare is off with its reason while no second client is open, and the reason is on a wrapper a disabled button cannot lose.
  assert.match(centre, /<WithReason reason=\{others \? null : NO_OTHER\}>\s*<Way icon=\{Columns2\} name="Compare" off=\{!others \|\| list === undefined\}/);
  assert.match(centre, /const others = useApp\(\(s\) => Object\.values\(s\.archives\)\.some\(\(a\) => a\.client && a\.id !== info\.archiveId\)\);/);
  // The table hands the head its own F6, its own view switch and its own menu, opened under the button.
  const editor = read("src/features/TableEditor.tsx");
  assert.match(editor, /ways=\{\{ model: pk\.openModel, icon: !!head\?\.iconField, grid: \(\) => \(tm\.setMode\("grid"\), sel && showRow\(sel\.active\.row, true\)\), menu: \(e\) => sel && menu\.onMenu\(e, "row", sel\.active\.row, sel\.active\.col\), show: /);
  assert.match(read("src/features/table/RecordPanel.tsx"), /<RecordCentre [^\n]*ways=\{p\.ways\} head=\{p\.head\} edited=\{saved\.state === "new" \? "new" : saved\.count\} was=\{saved\.formFields\} editor=\{p\.editor \?\? undefined\} \/>/);
});

test("the stage's display starts as the game draws it, and a file drawn from both sides stays so", () => {
  assert.deepEqual(optionsOf(AS_DRAWN, true), { wireframe: false, grid: false, textured: true, doubleSided: false });
  assert.deepEqual(optionsOf(AS_DRAWN, false), { wireframe: false, grid: false, textured: true, doubleSided: true });
  assert.deepEqual(optionsOf({ plain: true, wireframe: true, grid: true, both: true }, true), { wireframe: true, grid: true, textured: false, doubleSided: true });
  assert.equal(optionsOf({ ...AS_DRAWN, both: false }, false).doubleSided, true, "the choice cannot hide what the file shows");
  assert.equal(changedOf(AS_DRAWN), 0);
  assert.equal(changedOf({ ...AS_DRAWN, wireframe: true, grid: true }), 2);
});

test("the stage tools are the record view's alone, use the viewport's own handle, and keep the keyboard", () => {
  const stage = read("src/features/record/RecordStage.tsx");
  // Without `tools` the stage draws as it always did: the record editor's stage and the panel's are untouched.
  assert.match(stage, /const options = useMemo\(\(\) => \(tools \? optionsOf\(display, cull\) : bare \? optionsOf\(bare\.display, cull\) : cull \? OPTIONS : BOTH_SIDES\)/, "the Lineup's stages are drawn as its own page says; any other stage as before");
  assert.match(stage, /\{tools && \(\s*<StageTools/);
  assert.match(stage, /face=\{\(to\) => view\.current\?\.face\(to\)\} fit=\{\(\) => view\.current\?\.fit\(\)\}/);
  // Another model starts with every part shown.
  assert.match(stage, /useEffect\(\(\) => \(setHidden\(NO_PARTS\), setPointed\(null\)\), \[modelId\]\);/);
  assert.match(read("src/features/table/RecordCentre.tsx"), /tools=\{ways && \{ open: ways\.model, icon: ways\.icon, name \}\}/);
  const tools = read("src/features/record/StageTools.tsx");
  // A row that is off keeps the focus (a disabled button would drop it, and Escape with it).
  assert.equal(/<button[^>]*\sdisabled=/.test(tools), false);
  assert.match(tools, /aria-disabled=\{changed === 0\}/);
  assert.match(tools, /aria-disabled=\{p\.hidden\.size === 0\}/);
  // Escape leaves the whole-window stage, after any open list has taken its own Escape.
  assert.match(tools, /if \(e\.key !== "Escape" \|\| e\.defaultPrevented \|\| document\.querySelector\('\[aria-modal="true"\]'\)\) return;\s*e\.preventDefault\(\);\s*p\.setWide\(false\);/);
  // The viewport's new handle is additive: a fit, then a turn; the model stops turning.
  const view = read("src/components/ModelViewport.tsx");
  assert.match(view, /const face = \(to: ViewSide\) => \{[\s\S]*?fit\(\);\s*c\.turning = false;\s*setTurning\(false\);/);
  assert.match(view, /handle\.current = \{\n\s+fit, face, snapshot, picture, zoomTo, camera, setCamera, axes, turn, setTurn, spin: setTurning, nudge, setLens, aimAt,\n/);
});

test("in a table under 780 px the model gives way and the fields take its room: nothing stands over them", () => {
  const centre = readFileSync("src/features/table/RecordCentre.tsx", "utf8");
  assert.match(centre, /aria-label="The selected row's model" className="@container flex min-w-0 flex-1 flex-col overflow-hidden bg-bg-1 @max-\[780px\]:hidden"/);
  const panel = readFileSync("src/features/table/RecordPanel.tsx", "utf8");
  assert.match(panel, /p\.docked \? "w-\[clamp\(320px,27\.5%,394px\)\] @max-\[780px\]:w-auto @max-\[780px\]:min-w-0 @max-\[780px\]:flex-1"/);
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /<div className="@container flex h-full min-h-0 flex-col">/, "the table is the container both are measured against");
});

test("while the page of a row just chosen is read, the row before stays drawn: the strip and the keyboard keep their place", () => {
  const centre = readFileSync("src/features/table/RecordCentre.tsx", "utf8");
  assert.match(centre, /const row = p\.row \?\? \(p\.waiting && last\.current\?\.where === where \? last\.current\.row : undefined\);/, "only while a row is selected, and only a row of the same list");
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /waiting=\{!!sel && sel\.active\.row < total && !row\(sel\.active\.row\)\}/, "a selection beyond the rows shown is not waited for");
  assert.match(readFileSync("src/features/table/RecordPanel.tsx", "utf8"), /<RecordCentre info=\{info\} row=\{row\} waiting=\{p\.waiting\}/);
});
