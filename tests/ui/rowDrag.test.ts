// A row of the record view's list dragged onto the open row's model or Properties (src/features/table/rowDragRules.ts,
// rowDrag.ts, RowDrop.tsx, TileView.tsx) and the Lineup as "Compare models" (src/features/lineup).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { BAND, compareSays, DECIDE, dropSays, LINEUP_SAYS, mayDrag, moveKind, VALUES_NOTE, VALUES_TITLE, zoneOf } from "../../src/features/table/rowDragRules.ts";
import { fill, pairOf, pairWidened } from "../../src/features/lineup/rules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a press is a drag once the pointer has gone far, unless it goes up or down the list", () => {
  assert.equal(DECIDE, 6);
  assert.equal(moveKind(0, 0), null);
  assert.equal(moveKind(4, 4), null, "under six pixels it is still a press");
  assert.equal(moveKind(6, 0), "drag", "to the right: the way to the model");
  assert.equal(moveKind(-9, 2), "drag");
  assert.equal(moveKind(8, 8), "drag", "aslant is a drag: only a move mostly along the list selects");
  assert.equal(moveKind(4, 6), "drag", "just at one and a half to one");
  assert.equal(moveKind(3, 7), "select");
  assert.equal(moveKind(0, -12), "select", "up the list too");
});

test("the place under the pointer: the model's area by height alone, Properties whole, nothing elsewhere", () => {
  assert.equal(BAND, 85, "the reference's band (studio10.jsx:40)");
  assert.equal(zoneOf("stage", 300, 700), "compare");
  assert.equal(zoneOf("stage", 615, 700), "compare", "the band starts under 85 from the foot");
  assert.equal(zoneOf("stage", 616, 700), "lineup");
  assert.equal(zoneOf("stage", 699, 700), "lineup");
  assert.equal(zoneOf("values", 10, 700), "values");
  assert.equal(zoneOf("values", 690, 700), "values", "no band in Properties: where in it the row is let go does not matter");
  assert.equal(zoneOf(undefined, 300, 700), null, "the list, the rail, the title line: a drop does nothing");
  assert.equal(zoneOf("other", 300, 700), null);
});

test("which press may become a drag", () => {
  const ok = { column: true, button: 0, modified: false, touch: false, position: 7, open: 3, loaded: true };
  assert.equal(mayDrag(ok), true);
  assert.equal(mayDrag({ ...ok, position: 3 }), false, "the open row is never dragged: a drag from it selects");
  assert.equal(mayDrag({ ...ok, column: false }), false, "the tiles have no model beside them to drop on");
  assert.equal(mayDrag({ ...ok, button: 2 }), false, "the right button opens the row's menu");
  assert.equal(mayDrag({ ...ok, modified: true }), false, "Shift and Ctrl select");
  assert.equal(mayDrag({ ...ok, touch: true }), false, "a touch scrolls");
  assert.equal(mayDrag({ ...ok, open: undefined }), false, "no open row to compare with");
  assert.equal(mayDrag({ ...ok, loaded: false }), false);
});

test("the three places say what the reference's say", () => {
  assert.equal(compareSays("Long Sword", "Katana"), "Compare Long Sword with Katana");
  assert.equal(LINEUP_SAYS, "Add both to Lineup");
  assert.equal(VALUES_TITLE, "Compare values");
  assert.equal(VALUES_NOTE, "Review before editing");
  assert.match(dropSays("compare", "A", "B"), /^Compare A with B: /);
  assert.match(dropSays("lineup", "A", "B"), /^Add both to Lineup: A and B /);
  assert.match(dropSays("values", "A", "B"), /^Compare values: use values of B in A$/);
  assert.equal(dropSays(null, "A", "B"), "Drop B on the model or on Properties");
});

test("the Lineup's pair: the reference and the active slot's rows, and back to four", () => {
  assert.deepEqual(pairOf([10, 11, 12, 13], 0, 2), [10, 12], "the reference first");
  assert.deepEqual(pairOf([10, 11, 12, 13], 3, 1), [13, 11]);
  assert.equal(pairOf([10, 11, 12, 13], 1, 1), null, "one slot is no pair");
  assert.equal(pairOf([10, null, 12, 13], 0, 1), null, "an empty slot is no pair");
  assert.deepEqual(pairWidened([5, 9], 100), fill([5, 9], 100));
  assert.deepEqual(pairWidened([5, 9], 100), [5, 9, 10, 11]);
  assert.deepEqual(pairWidened([9, 5], 100), [9, 5, 6, 7], "the pair keeps its order: A is slot 1");
});

test("the list's press: selected on its release, on a move along the list, or dragged", () => {
  const view = read("src/features/table/TileView.tsx");
  assert.match(view, /onPointerDown=\{\(e\) => press\(e, pos\)\}\n\s+onMouseDown=\{\(e\) => void \(held\.current === pos \|\| p\.onTileDown\(e, pos\)\)\}/, "a press that may be a drag does not select at once: the dragged row would be the open one");
  // Review 2026-12-25: the release is heard on the list, not as a row's click, which a press let go a pixel over the
  // next row never gets; and a run of rows reaches the row the pointer is over when the move is known for one.
  assert.match(view, /const release = \(\) => \{\n\s+const pos = held\.current;\n\s+if \(pos !== null\) \(\(held\.current = null\), p\.onTileDown\(PLAIN, pos, false\)\);\n\s+\};/);
  assert.match(view, /onContextMenu=\{\(e\) => e\.preventDefault\(\)\}\n\s+onPointerUp=\{release\}/);
  assert.match(view, /p\.onTileDown\(PLAIN, pos\);\n\s+const over = document\.elementFromPoint\(e\.clientX \+ dx, e\.clientY \+ dy\)\?\.closest<HTMLElement>\('\[role="gridcell"\]'\)\?\.id;\n\s+if \(over\?\.startsWith\(`\$\{gridId\}-tile-`\)\) p\.onTileEnter\(Number\(over\.slice\(gridId\.length \+ 6\)\), 1\);/);
  // Only its own table's model and Properties take a row, and only the table and list the drag began on.
  assert.match(view, /if \(under\?\.dataset\.rowTable !== String\(tableId\)\) return null;/);
  assert.match(view, /const drawn = `\$\{p\.info\.state\.revision\}\|\$\{JSON\.stringify\(p\.head\?\.path \?\? null\)\}`;/);
  assert.match(view, /useEffect\(\(\) => void \(useRowDrag\.getState\(\)\.drag\?\.tableId === tableId && useRowDrag\.setState\(\{ drag: null \}\)\), \[drawn, tableId\]\);/, "an undo or a step to another list while the button is held ends the drag");
  assert.match(view, /held\.current = null;\n\s+const open = sel\?\.active\.row,/, "every press starts anew: one let go off its row leaves nothing held");
  assert.match(view, /if \(kind === "select"\) \{/, "along the list a drag selects a run of rows, as before");
  assert.match(view, /modified: e\.shiftKey \|\| e\.ctrlKey \|\| e\.metaKey \|\| e\.altKey, touch: e\.pointerType === "touch"/);
  assert.match(view, /open: \{ index: shown\.index, name: nameOf\(shown\), icon: shown\.icon \}, row: \{ index: from\.index, name: nameOf\(from\), icon: from\.icon \}/, "rows by their places in the list, not on the page");
  assert.match(view, /drop: \(u\) => void \(now\.current === began && dropRow\(pair, zoneAt\(u, tableId\), list, count\)\),\n\s+end: \(\) => useRowDrag\.setState\(\{ drag: null \}\),/, "Escape, a lost pointer and the drop all end it");
  assert.match(view, /closest<HTMLElement>\("\[data-row-drop\]"\)/, "the place is what lies under the pointer: the hints take no pointer");
  assert.match(view, /usePointerDrag\(\)/, "pointer events: the app's window takes HTML drops for files");
  assert.doesNotMatch(view, /draggable|onDragStart|dataTransfer/);
  // The selection hook takes what a press says of itself, not the event.
  // The selection hook takes what a press says of itself, not the event; a click's press is over, so the moves that
  // follow it select nothing (seen in the window: a row dragged after a click took rows of the list with it).
  assert.match(read("src/features/table/useSelection.ts"), /const onTileDown = \(e: Pick<React\.MouseEvent, "button" \| "shiftKey" \| "ctrlKey" \| "metaKey">, position: number, pressed = true\) => \{\n\s+if \(e\.button !== 0\) return;\n\s+drag\.current = pressed \? "rows" : null;/);
});

test("a drop: the pair, the Lineup or the values, and nothing written by it", () => {
  const drag = read("src/features/table/rowDrag.ts");
  assert.match(drag, /if \(zone === "compare"\) return showLineup\(\{ tableId: drag\.tableId, list, slots: rows, chosen: 2, pair: true \}\);/);
  assert.match(drag, /if \(zone === "lineup"\) return void openLineup\(drag\.tableId, list, rows, count\)\.catch\(/);
  assert.match(drag, /if \(zone === "values"\) useValuesAsked\.setState\(\{ tableId: drag\.tableId, rows, at: Date\.now\(\) \}\);/);
  assert.match(drag, /const rows = \[drag\.open\.index, drag\.row\.index\];/, "the open row first: it is A, slot 1 and the row a value is given to");
  assert.doesNotMatch(drag, /\brun\(|tableSet|tableEdit|invoke\(|api\./, "a drop writes nothing and reads nothing itself");
  assert.match(drag, /if \(Date\.now\(\) - at < WAIT_MS\) open\(rows\);/, "an ask nothing took in time opens nothing later");
  const editor = read("src/features/record/useRecordEditor.tsx");
  assert.match(editor, /useValuesAsk\(a\.info\.tableId, \(rows\) => compare\(false, rows\)\);/);
  assert.match(editor, /void \(given \? Promise\.resolve\(given\) : a\.rowIndexes\(\)\)/, "the table's own compare, on the two rows in place of the selected ones");
  assert.match(editor, /if \(given && each\.length !== given\.length\) return void a\.toast\("warn", "These rows cannot be compared here/, "never another row in the place of the open one: a value given there would go to it");
});

test("the places a row can be let go, and what stands over them", () => {
  const centre = read("src/features/table/RecordCentre.tsx");
  assert.match(centre, /<div data-row-drop="stage" data-row-table=\{info\.tableId\} className="relative flex min-h-0 flex-1 flex-col">/, "the model and the line under it");
  assert.match(centre, /<\/Suspense>\n\s+<StageDrop tableId=\{info\.tableId\} \/>/);
  const panel = read("src/features/table/RecordPanel.tsx");
  assert.match(panel, /data-row-drop=\{p\.docked && !trying \? "values" : undefined\}/, "Properties beside the model, and not while a value is tried");
  assert.match(panel, /const takesRow = useRowDrag\(\(s\) => s\.drag\?\.tableId === info\.tableId\) && p\.docked && !trying;/);
  assert.match(panel, /data-row-drop=\{p\.docked && !trying \? "values" : undefined\}\n\s+data-row-table=\{info\.tableId\}/);
  // The last things of the panel, over its fields: the place for a row, and the details of the stage's labelled parts.
  assert.match(panel, /\{takesRow && <ValuesDrop tableId=\{info\.tableId\} editable=\{info\.editable\} \/>\}\n\s+\{parting && parts && <PartDetails shown=\{parts\} \/>\}\n\s+<\/aside>/);
  const drop = read("src/features/table/RowDrop.tsx");
  assert.equal(drop.match(/pointer-events-none/g)?.length, 3, "neither place nor the name beside the pointer takes the pointer");
  assert.match(drop, /grid-rows-\[minmax\(0,1fr\)_73px\] gap-\[9px\]/, "the reference's two tiles: the area, and 73 at its foot");
  assert.match(drop, /absolute inset-2 z-20/);
  assert.match(drop, /absolute inset-\[7px\] z-30/);
  assert.match(drop, /\{editable \? "Use selected values from " : "See the values of "\}<b[^>]*>\{drag\.row\.name\}<\/b>\{editable \? " in " : " beside those of "\}<b[^>]*>\{drag\.open\.name\}<\/b>\./, "a table that cannot be changed promises no editing");
  assert.match(drop, /\{editable \? VALUES_NOTE : VALUES_READ_ONLY\}/);
  assert.match(drop, /<span role="status" data-row-said className="sr-only">\{drag \? dropSays\(drag\.zone, drag\.open\.name, drag\.row\.name\) : ""\}<\/span>/, "the line stays in the page between drags, so its first words are read");
  assert.equal(drop.match(/const drag = useDragOf\(tableId\);/g)?.length, 2, "the two places are not drawn again with every move of the pointer");
  assert.match(drop, /motion-safe:transition-colors motion-safe:duration-\(--motion-fast\)/, "no motion where it is not wanted");
  assert.match(read("src/features/table/TileView.tsx"), /\{list\}\n\s+<RowGhost tableId=\{p\.info\.tableId\} \/>/);
});

test("two rows alone are Compare models, a page of its own (tests/ui/pairPage.test.ts); the Lineup stands four", () => {
  const page = read("src/features/lineup/LineupLayer.tsx");
  assert.doesNotMatch(page, /setPair|[^.]pair \?/, "the Lineup has no two-slot way of its own left");
  assert.match(page, /const slotName = \(i: number\) => String\(i \+ 1\);/);
  assert.match(page, /className="grid min-h-0 flex-1 grid-cols-4 divide-x divide-line"/);
  assert.match(page, /const said = touched \? null : filledSaid\(lineup\.chosen\);/);
  assert.match(page, /onClick=\{\(\) => two && showLineup\(\{ tableId, list, slots: two, chosen: 2, pair: true \}\)\}/, "Compare pair, from the Lineup: the reference is A");
  assert.match(page, /const key = `\$\{open\.tableId\}:\$\{open\.pair \? "pair" : "four"\}:\$\{open\.slots\.join\(","\)\}`;/, "each starts anew");
  assert.match(page, /return open\.pair \? <PairPage key=\{key\} lineup=\{open\} close=\{close\} \/> : <Window key=\{key\} lineup=\{open\} close=\{close\} \/>;/);
  assert.match(page, /^import PairPage from "\.\/PairPage";$/m, "drawn with the Lineup's own code: one window follows the other with no empty moment between");
  assert.doesNotMatch(page, /api\.(?!tableView\b)\w+\(/, "still reading only");
  assert.match(read("src/features/lineup/ask.ts"), /chosen: number; pair\?: boolean \}/);
  // And back: the pair's two with the rows next to them, where both are of one list.
  assert.match(read("src/features/lineup/PairPage.tsx"), /onClick=\{\(\) => oneTable && count !== undefined && showLineup\(\{ tableId: sides\[0\]\.tableId, list: sides\[0\]\.list, slots: pairWidened\(\[sides\[0\]\.index, sides\[1\]\.index\], count\), chosen: 2 \}\)\}/);
});
