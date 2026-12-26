// "Quick tools" of the row in the record view: eight ways around its name, by Q, a right click or the command.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isQuickKey, isStill, NO_CHANGES, NO_MODELS, NO_OTHER_CLIENT, quickKey, quickTools, spoke, wheelAt } from "../../src/features/record/quickTools.ts";
import { COMMANDS } from "../../src/features/commandRules.ts";

const plain = { ctrlKey: false, metaKey: false, altKey: false, shiftKey: false };

test("the eight tools in the reference's order, each off only with its reason", () => {
  const all = quickTools({ listed: true, others: true });
  assert.deepEqual(all.map((t) => t.name), ["Links", "Workshop", "Compare", "Editor", "History", "Grid", "Find field", "Review"]);
  assert.ok(all.every((t) => t.off === null));
  const alone = quickTools({ listed: true, others: false });
  assert.equal(alone.find((t) => t.id === "compare")!.off, NO_OTHER_CLIENT);
  assert.deepEqual(alone.filter((t) => t.off).map((t) => t.id), ["compare"]);
  const loose = quickTools({ listed: false, others: true });
  assert.deepEqual(loose.filter((t) => t.off).map((t) => t.id), ["links", "compare"], "a row the links do not know has neither");
});

test("a tool with nothing behind it now keeps its place and its number and says why", () => {
  const bare = quickTools({ listed: true, others: true, models: false, changed: false, editor: false });
  assert.deepEqual(bare.map((t) => t.id), ["links", "workshop", "compare", "editor", "history", "grid", "find", "review"], "eight, in their places: 4 is never History");
  assert.deepEqual(bare.filter((t) => t.off).map((t) => t.id), ["workshop", "editor", "review"]);
  assert.equal(bare.find((t) => t.id === "workshop")!.off, NO_MODELS);
  assert.equal(bare.find((t) => t.id === "review")!.off, NO_CHANGES);
  // The same words as the table's own Open model and the command say.
  assert.ok(readFileSync("src/features/table/usePick.ts", "utf8").includes(`a.toast("warn", "${NO_MODELS}")`));
  const review = COMMANDS.find((c) => c.id === "review.all")!;
  assert.equal(review.why!({ unsaved: 0, waiting: 0 } as never), NO_CHANGES);
  assert.equal(review.why!({ unsaved: 0, waiting: 2 } as never), null);
  assert.ok(quickTools({ listed: true, others: true, models: true, changed: true, editor: true }).every((t) => t.off === null));
  // Every reason fits the four lines the wheel's middle has for it (about 26 letters a line at 150 px).
  for (const t of [...bare, ...quickTools({ listed: false, others: false })]) assert.ok((t.off ?? "").length <= 100, t.off ?? "");
});

test("Q alone opens it: never with a modifier, held down, or while text is composed", () => {
  assert.ok(isQuickKey({ key: "q", ...plain }));
  assert.ok(isQuickKey({ key: "Q", ...plain }), "Caps Lock");
  assert.ok(!isQuickKey({ key: "q", ...plain, ctrlKey: true }));
  assert.ok(!isQuickKey({ key: "q", ...plain, altKey: true }));
  assert.ok(!isQuickKey({ key: "Q", ...plain, shiftKey: true }));
  assert.ok(!isQuickKey({ key: "q", ...plain, repeat: true }));
  assert.ok(!isQuickKey({ key: "q", ...plain, isComposing: true }));
  assert.ok(!isQuickKey({ key: "w", ...plain }));
});

test("in the wheel: 1 to 8 run, arrows and Tab go round, Enter runs the one shown, Esc and Q close", () => {
  assert.deepEqual(quickKey({ key: "3", ...plain }, 0, 8), { kind: "run", at: 2 });
  assert.equal(quickKey({ key: "9", ...plain }, 0, 8), null, "no ninth");
  assert.deepEqual(quickKey({ key: "ArrowRight", ...plain }, 7, 8), { kind: "move", at: 0 });
  assert.deepEqual(quickKey({ key: "ArrowLeft", ...plain }, 0, 8), { kind: "move", at: 7 });
  assert.deepEqual(quickKey({ key: "Tab", ...plain, shiftKey: true }, 3, 8), { kind: "move", at: 2 });
  assert.deepEqual(quickKey({ key: "Tab", ...plain }, 3, 8), { kind: "move", at: 4 });
  assert.deepEqual(quickKey({ key: "Enter", ...plain }, 5, 8), { kind: "run", at: 5 });
  assert.deepEqual(quickKey({ key: " ", ...plain }, 5, 8), { kind: "run", at: 5 });
  assert.deepEqual(quickKey({ key: "Escape", ...plain }, 5, 8), { kind: "close" });
  assert.deepEqual(quickKey({ key: "q", ...plain }, 5, 8), { kind: "close" });
  assert.equal(quickKey({ key: "3", ...plain, ctrlKey: true }, 0, 8), null, "Ctrl+3 is the window's own key, not the wheel's");
  assert.equal(quickKey({ key: "x", ...plain }, 0, 8), null);
});

test("a key held down moves on, and neither closes the wheel nor runs a tool", () => {
  const held = { ...plain, repeat: true };
  assert.deepEqual(quickKey({ key: "q", ...held }, 0, 8), { kind: "wait" }, "the Q that opened it, still down");
  assert.deepEqual(quickKey({ key: "Escape", ...held }, 0, 8), { kind: "wait" });
  assert.deepEqual(quickKey({ key: "Enter", ...held }, 2, 8), { kind: "wait" }, "the Enter that chose it in a menu, still down");
  assert.deepEqual(quickKey({ key: " ", ...held }, 2, 8), { kind: "wait" });
  assert.deepEqual(quickKey({ key: "3", ...held }, 0, 8), { kind: "wait" });
  assert.equal(quickKey({ key: "9", ...held }, 0, 8), null, "still no ninth");
  assert.deepEqual(quickKey({ key: "ArrowRight", ...held }, 1, 8), { kind: "move", at: 2 }, "arrows go round while held");
  assert.deepEqual(quickKey({ key: "Tab", ...held }, 7, 8), { kind: "move", at: 0 });
});

test("the first tool stands at the top and the rest go clockwise; the wheel never leaves the window", () => {
  assert.deepEqual(spoke(0, 8, 100), { x: 0, y: -100 });
  assert.deepEqual(spoke(2, 8, 100), { x: 100, y: -0 });
  assert.deepEqual(spoke(4, 8, 100), { x: 0, y: 100 });
  assert.deepEqual(spoke(6, 8, 100), { x: -100, y: 0 });
  const win = { width: 1100, height: 700 };
  assert.deepEqual(wheelAt(550, 350, 332, win), { x: 550, y: 350 });
  assert.deepEqual(wheelAt(5, 5, 332, win), { x: 176, y: 176 });
  assert.deepEqual(wheelAt(1095, 695, 332, win), { x: 924, y: 524 });
  assert.deepEqual(wheelAt(10, 10, 332, { width: 300, height: 300 }), { x: 150, y: 150 }, "a window smaller than the wheel: its middle");
  assert.ok(isStill({ x: 10, y: 10 }, { x: 13, y: 12 }));
  assert.ok(!isStill({ x: 10, y: 10 }, { x: 16, y: 10 }), "a right drag is the stage's own");
});

test("the wheel is asked for on the stage alone, stands down for boxes and menus, and leads only to ways the studio has", () => {
  const wheel = readFileSync("src/features/record/QuickWheel.tsx", "utf8");
  assert.match(wheel, /const onStage = \(target: EventTarget\) => target instanceof Element && !!target\.closest\("\[data-stage-keys\]"\) && !target\.closest\(OWN\);/);
  assert.match(wheel, /if \(!on \|\| e\.defaultPrevented \|\| !isQuickKey\(\{ \.\.\.e, isComposing: e\.nativeEvent\.isComposing \}\) \|\| !onStage\(e\.target\)\) return;/);
  assert.match(wheel, /if \(!on \|\| !from \|\| !onStage\(e\.target\) \|\| !isStill\(from, \{ x: e\.clientX, y: e\.clientY \}\)\) return;/);
  assert.match(wheel, /if \(tool\.off\) return setWhy\(tool\.off\);/, "a tool that is off says why and runs nothing");
  assert.match(wheel, /role="dialog" aria-modal="true" aria-label=\{`Quick tools for \$\{p\.name\}`\}/, "the window's own shortcuts stand down while it is open");
  // The keyboard never ends on nothing (each seen in the real window: REDESIGN.md, "Quick tools").
  assert.match(wheel, /const giveBack = \(\) => \(drawn\(p\.at\.back\) \? p\.at\.back : p\.home\(\)\)\?\.focus\(\{ preventScroll: true \}\);/, "where it was, or the stage or the list of rows when that is no longer drawn");
  assert.match(wheel, /const leave = \(\) => \{\s*p\.onClose\(\);\s*giveBack\(\);\s*\};/, "closed on nothing, the keyboard is where it was");
  assert.match(wheel, /p\.onClose\(\);\s*(?:\/\/[^\n]*\n\s*)*giveBack\(\);\s*p\.run\(tool\.id\);/, "back where it was BEFORE the tool runs: the window a tool opens gives it back there");
  assert.match(wheel, /home: \(\): HTMLElement \| null => stage\(\) \?\? rows\(\),/);
  assert.match(wheel, /\(drawn\(was\) \? was : \(stage\(\) \?\? rows\(\)\)\)\?\.focus\(\{ preventScroll: true \}\);/, "the row gone under the open wheel");
  assert.match(wheel, /<div className="pointer-events-none absolute top-1\/2 left-1\/2 flex w-\[150px\]/, "the words in the middle take no press from the tools whose corners they reach");
  // The Grid tool (and the head's Grid): the grid takes the keyboard with the row it shows.
  assert.match(readFileSync("src/features/TableEditor.tsx", "utf8"), /grid: \(\) => \(tm\.setMode\("grid"\), sel && showRow\(sel\.active\.row, true\)\)/);
  assert.match(readFileSync("src/features/table/useFocusRow.ts", "utf8"), /showRow: \(row: number, asked\?: boolean\) => setWaiting\(\{ row, of: view, asked \}\)/);
  assert.match(wheel, /const back = \(\): HTMLElement \| null => \(document\.activeElement instanceof HTMLElement && document\.activeElement !== document\.body \? document\.activeElement : \(stage\(\) \?\? rows\(\)\)\);/, "asked from a menu, nothing has the keyboard: the stage takes it, or the list of rows where no stage is drawn");
  assert.equal(wheel.match(/back: back\(\)/g)?.length, 2, "by the key or the command, and by the right click");
  assert.match(wheel, /onMouseDown=\{\(e\) => \{ if \(e\.target !== e\.currentTarget\) return; e\.preventDefault\(\); if \(e\.button !== 2\) leave\(\); \}\}/, "a press outside is not the page's, and a right press waits for its menu to be asked");
  assert.match(wheel, /onContextMenu=\{\(e\) => \{ e\.preventDefault\(\); if \(e\.target === e\.currentTarget\) leave\(\); \}\}/, "no menu of the window's under the wheel; a right press inside it asks for nothing");
  assert.match(wheel, /<div ref=\{box\} role="menu" [^>]*aria-activedescendant=\{`quick-tool-\$\{at\}`\} tabIndex=\{-1\} onKeyDown=\{onKey\}/, "the list of tools has the keyboard, so its tool is the one said");
  assert.match(wheel, /if \(key\.kind === "wait"\) return;/);
  assert.match(wheel, /const off = why \?\? shown\?\.off \?\? null;/, "the reason is said as soon as the tool is stood on");
  assert.match(wheel, /return el && el\.getClientRects\(\)\.length > 0 \? el : null;/, "a stage that is not drawn is no place for the wheel or the keyboard");
  const centre = readFileSync("src/features/table/RecordCentre.tsx", "utf8");
  assert.match(centre, /const quick = useQuickWheel\(info\.tableId, !!p\.row && !!ways\);/, "for the selected row, never the one kept on the stage while the next is read");
  assert.doesNotMatch(centre, /quickTools\([^)]*\)\.filter/, "no tool is taken out: the numbers stay");
  assert.match(centre, /void runCommand\(id === "history" \? "table\.history" : id === "find" \? "record\.find" : "review\.all"\);/);
  assert.match(centre, /\{quick\.open && row && <QuickWheel /);
  const command = COMMANDS.find((c) => c.id === "record.tools")!;
  assert.equal(command.menu, "View");
  assert.equal(command.keys, undefined, "no key of the window's: Q is the stage's own");
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /if \(tableId === undefined \|\| !askTools\(tableId\)\) s\.toast\("info", "Select a row in the record view first/);
});
