import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { canRedo, canUndo, drawsAnew, editableFiles, history, keyAct, latestOnly, meshesOf, nothingTyped, partLine, previewLine, previewOf, stateLine, TYPING } from "../../src/features/legacy/meshDoc.ts";
import { NO_RESHAPE } from "../../src/features/legacy/mlxRules.ts";
import { forgetHolder, hasDocs, keptByOthers, newKept, noteDoc, noteTyped, PENDING, pendingOf, SHARED, TYPED } from "../../src/lib/legacy/meshDocHeld.ts";

const doc = (over: object = {}) => ({ docId: 7, archiveId: 1, entry: 4, title: "Item\\3DO\\bow.3DO", kind: "item" as "item" | "character", bones: 0, ids: 0, kept: [], unkept: null as string | null, revision: 3, vertices: 1200, triangles: 1, frames: 0, steps: [] as string[], done: 0, preview: null as string | null, changed: false, stale: false, notes: [], views: 1, holders: ["tab"], mostSteps: 200, ...over });

test("a document says where its steps are: only shown, in the change list, or unable to go there", () => {
  assert.match(stateLine(doc()), /^No step yet/);
  assert.equal(stateLine(doc({ steps: ["Moved 1, 0, 0"], done: 1, changed: true })), "1 step in effect, not in the client's change list yet.");
  assert.equal(stateLine(doc({ steps: ["a", "b", "c"], done: 1, changed: true })), "1 step in effect (2 more are undone), not in the client's change list yet.");
  assert.equal(stateLine(doc({ steps: ["a", "b"], done: 2 })), "2 steps in effect: the client's change list has the model so.");
  assert.equal(stateLine(doc({ steps: ["a", "b"], done: 1 })), "1 step in effect (1 more is undone): the client's change list has the model so.");
  // Every step undone after it was added: none in effect, and the list still has the earlier model.
  assert.equal(stateLine(doc({ steps: ["a"], done: 0, changed: true })), "No step in effect (1 is undone): the client's change list still has the model with steps that are undone here.");
  assert.equal(stateLine(doc({ steps: ["a", "b"], done: 0 })), "No step in effect (2 are undone).");
  assert.match(stateLine(doc({ steps: ["a"], done: 1, changed: true, stale: true })), /another file here .* cannot be added .* Save as .* Start over/);
  // A stale document with no step simply shows the file: nothing is held back.
  assert.match(stateLine(doc({ stale: true })), /^No step yet/);
});

test("its one part is counted, and a preview is said to be one", () => {
  assert.equal(partLine(doc()), "One part: 1,200 vertices, 1 triangle. Each is named by its place in the file: a turn, a move or a UV step changes none of them; an edit that adds or takes away points or faces writes the file anew, and a mesh taken from a model file brings its own.");
  // A character mesh says its bones, and nothing of the whole-mesh steps it does not take.
  const body = doc({ kind: "character", bones: 31 });
  assert.match(partLine(body), /^One part: 1,200 vertices, 1 triangle, 31 bones\. /);
  assert.doesNotMatch(partLine(body), /turn|model file/);
  assert.equal(stateLine(body), "No step yet. Edit its points and faces: each edit is a step here.");
  assert.match(partLine(doc({ vertices: 1, triangles: 2, frames: 1 })), /^One part: 1 vertex, 2 triangles, 1 vertex frame that moves with them\./);
  assert.match(partLine(doc({ frames: 3 })), /3 vertex frames that move with them/);
  assert.equal(previewLine(doc()), null);
  assert.equal(previewLine(doc({ preview: "Moved 1, 0, 0" })), "Shown and not made: Moved 1, 0, 0. A preview is never saved.");
  assert.deepEqual(history(doc({ steps: ["a", "b", "c"], done: 2 })), [{ words: "a", made: true }, { words: "b", made: true }, { words: "c", made: false }]);
  assert.deepEqual([canUndo(null), canRedo(null), canUndo(doc()), canRedo(doc())], [false, false, false, false]);
  assert.deepEqual([canUndo(doc({ steps: ["a", "b"], done: 1 })), canRedo(doc({ steps: ["a", "b"], done: 1 }))], [true, true]);
  assert.deepEqual([canUndo(doc({ steps: ["a"], done: 1 })), canRedo(doc({ steps: ["a"], done: 1 }))], [true, false]);
});

test("Ctrl+Z and Ctrl+Y are the document's, never while a box is typed in", () => {
  const key = (k: string, more: object = {}) => ({ key: k, ctrlKey: true, metaKey: false, shiftKey: false, altKey: false, ...more });
  assert.equal(keyAct(key("z"), false), "undo");
  assert.equal(keyAct(key("Z", { shiftKey: true }), false), "redo");
  assert.equal(keyAct(key("y"), false), "redo");
  assert.equal(keyAct(key("z", { ctrlKey: false, metaKey: true }), false), "undo");
  assert.equal(keyAct(key("z"), true), null, "a box has its own undo");
  assert.equal(keyAct(key("z", { ctrlKey: false }), false), null);
  assert.equal(keyAct(key("z", { altKey: true }), false), null);
  assert.equal(keyAct(key("y", { shiftKey: true }), false), null);
  assert.equal(keyAct(key("s"), false), null);
});

test("what is typed is shown as a preview; boxes that change nothing take it away; a box that holds no number changes nothing shown", () => {
  assert.deepEqual(previewOf(NO_RESHAPE), { edit: null });
  assert.ok(nothingTyped(NO_RESHAPE));
  const zero = { ...NO_RESHAPE, turned: ["0", " 0 ", ""], uvScaled: ["1", "1.0"] };
  assert.ok(nothingTyped(zero));
  assert.deepEqual(previewOf(zero), { edit: null });
  const moved = previewOf({ ...NO_RESHAPE, moved: ["1.5", "", "-2"] });
  assert.deepEqual("edit" in moved && moved.edit, { turned: [0, 0, 0], moved: [1.5, 0, -2], flipU: false, flipV: false, uvScaled: [1, 1], uvMoved: [0, 0] });
  const flipped = previewOf({ ...NO_RESHAPE, flipV: true });
  assert.ok("edit" in flipped && flipped.edit?.flipV);
  assert.ok(!nothingTyped({ ...NO_RESHAPE, flipU: true }));
  // Half a number, a letter, a scale of 0: no answer, so the document keeps what it shows.
  for (const texts of [{ ...NO_RESHAPE, moved: ["-", "", ""] }, { ...NO_RESHAPE, turned: ["x", "", ""] }, { ...NO_RESHAPE, uvScaled: ["0", ""] }]) {
    const answer = previewOf(texts);
    assert.ok("why" in answer && answer.why.length > 0, JSON.stringify(texts));
    assert.ok(!nothingTyped(texts));
  }
});

test("a row's item and character meshes are the files edited, each once, and its parts are found by their file", () => {
  const parts = [
    { mesh: "Character\\Human\\3DC\\a.3DC", reader: "character" },
    { mesh: "Item\\3DO\\bow.3DO", reader: "item" },
    { mesh: "item\\3do\\BOW.3do", reader: "item" },
    { mesh: "Item\\3DO\\quiver.3DO", reader: "item" },
  ];
  assert.deepEqual(editableFiles(parts), ["Character\\Human\\3DC\\a.3DC", "Item\\3DO\\bow.3DO", "Item\\3DO\\quiver.3DO"]);
  assert.deepEqual(editableFiles([{ mesh: "Monster\\3DC\\a.3DC", reader: "cloth" }]), [], "a mesh read as cloth has no document");
  const names = ["Character\\Human\\3DC\\a.3DC", "data\\Item\\3DO\\bow.3DO", "Item\\3DO\\quiver.3DO", "Item\\3DO\\bow.3do"];
  assert.deepEqual(meshesOf(names, "Item\\3DO\\bow.3DO"), [1, 3]);
  assert.deepEqual(meshesOf(names, "Item\\3DO\\quiver.3DO"), [2]);
  assert.deepEqual(meshesOf(names, "Item\\3DO\\none.3DO"), []);
});

test("every tab on a document with steps says what closing would lose, shown or not, alone or together", () => {
  const kept = newKept();
  const said = (docId: number, changed: boolean, holders: string[]) => noteDoc({ docId, archiveId: 1, changed, holders }, kept).sort();
  assert.equal(pendingOf("row", kept), null);
  assert.deepEqual(said(1, true, ["row"]), ["row"]);
  assert.equal(pendingOf("row", kept), PENDING);
  // Another of its documents with nothing to lose is shown: the first one's steps are still what closing would lose.
  said(2, false, ["row"]);
  assert.equal(pendingOf("row", kept), PENDING);
  // The file's own tab opens the first document too. Both say it: the window, the client or both tabs can close in
  // one go, and a Replace from elsewhere asks before it shows either of them the new file.
  assert.deepEqual(said(1, true, ["file", "row"]), ["file", "row"]);
  assert.deepEqual([pendingOf("row", kept), pendingOf("file", kept)], [SHARED, SHARED]);
  assert.ok(SHARED.startsWith(PENDING));
  // The row's tab closes: the tab behind it, which never made a step, says at once that it alone has them now.
  assert.deepEqual(forgetHolder("row", kept), { held: true, others: ["file"] });
  assert.equal(pendingOf("file", kept), PENDING);
  assert.ok(hasDocs(1, kept) && !hasDocs(2, kept));
  // The backend tells the same; then that the steps went into the change list; then that the list replaced them.
  assert.deepEqual(said(1, true, ["file"]), ["file"]);
  said(1, false, ["file"]);
  assert.equal(pendingOf("file", kept), null);
  said(1, true, ["file"]);
  assert.equal(pendingOf("file", kept), PENDING);
  // Told with no tab left, the document is forgotten, and the tab it was told of last is answered once more.
  assert.deepEqual(said(1, true, []), ["file"]);
  assert.equal(pendingOf("file", kept), null);
  assert.deepEqual(forgetHolder("file", kept), { held: false, others: [] });
  assert.equal(kept.docs.size, 0);
});

test("closing a tab asks nothing when a tab that stays keeps its steps, and asks when they would all go", () => {
  const kept = newKept();
  noteDoc({ docId: 1, archiveId: 1, changed: true, holders: ["file", "row"] }, kept);
  // One of the two closes: the other keeps the document, so nothing is lost.
  assert.ok(keptByOthers("row", ["row"], kept));
  assert.ok(keptByOthers("file", ["file"], kept));
  // Both close together (the client's tab, or the window): the steps would go.
  assert.ok(!keptByOthers("row", ["file", "row"], kept));
  // Typing in the closing tab is its own, whoever else shows the model.
  noteTyped("row", "row:mesh-edit:1:bow", true, kept);
  assert.ok(!keptByOthers("row", ["row"], kept));
  noteTyped("row", "row:mesh-edit:1:bow", false, kept);
  // Another of its documents is its alone: closing loses that one.
  noteDoc({ docId: 2, archiveId: 1, changed: true, holders: ["row"] }, kept);
  assert.ok(!keptByOthers("row", ["row"], kept));
  // A tab with nothing to lose is not "kept by others": the store's own text decides, as for any tab.
  assert.ok(!keptByOthers("other", ["other"], kept));
  // After the first of the two closed, the one left is alone on the steps: closing it asks.
  forgetHolder("row", kept);
  assert.ok(!keptByOthers("file", ["file"], kept));
  assert.equal(pendingOf("file", kept), PENDING);
});

test("an answer that comes after its tab closed does not bring the tab's document back", () => {
  const kept = newKept();
  const open = new Set(["row", "file"]);
  const said = (holders: string[]) => noteDoc({ docId: 1, archiveId: 1, changed: true, holders }, kept, (h) => open.has(h));
  said(["row"]);
  // "Make it a step", then the tab is closed and the question answered before the step's answer is back.
  forgetHolder("row", kept);
  open.delete("row");
  assert.deepEqual(said(["row"]), []);
  assert.equal(kept.docs.size, 0);
  // A tab opened later under the same key starts with nothing to lose.
  open.add("row");
  assert.equal(pendingOf("row", kept), null);
  // Of two tabs, only the one still there is noted.
  open.delete("row");
  assert.deepEqual(said(["file", "row"]), ["file"]);
  assert.deepEqual([pendingOf("file", kept), pendingOf("row", kept)], [PENDING, null]);
});

test("an edit that is typed and not made is something closing the tab would lose, until it is made or cleared", () => {
  const kept = newKept();
  noteTyped("row", "row:mesh-edit:1:bow", true, kept);
  noteTyped("row", "row:mesh-edit:1:quiver", true, kept);
  assert.equal(pendingOf("row", kept), TYPED);
  assert.equal(pendingOf("file", kept), null);
  noteTyped("row", "row:mesh-edit:1:bow", false, kept);
  assert.equal(pendingOf("row", kept), TYPED, "the other file's boxes are still typed in");
  // Steps are said before typing: they are the larger loss.
  noteDoc({ docId: 1, archiveId: 1, changed: true, holders: ["row"] }, kept);
  assert.equal(pendingOf("row", kept), PENDING);
  noteDoc({ docId: 1, archiveId: 1, changed: false, holders: ["row"] }, kept);
  noteTyped("row", "row:mesh-edit:1:quiver", false, kept);
  assert.equal(pendingOf("row", kept), null);
  noteTyped("row", "row:mesh-edit:1:bow", true, kept);
  forgetHolder("row", kept);
  assert.equal(pendingOf("row", kept), null);
  assert.equal(kept.typed.size, 0);
});

test("a view draws each revision of a document once, whoever asks, and a document it never drew once in any case", () => {
  const kept = new Map<string, number>();
  // Never drawn: what the view was opened on may have been a step or a preview that is gone since.
  assert.equal(drawsAnew(10, 7, 0, kept), true);
  // The panel and the view's own listener both hear of revision 1: it is drawn once.
  assert.equal(drawsAnew(10, 7, 1, kept), true);
  assert.equal(drawsAnew(10, 7, 1, kept), false);
  // A tab that comes back to the front with its document as it was draws nothing anew; another view of it does.
  assert.equal(drawsAnew(10, 7, 1, kept), false);
  assert.equal(drawsAnew(11, 7, 1, kept), true);
  // An undo goes back to bytes drawn before under a new revision: it is drawn.
  assert.equal(drawsAnew(10, 7, 2, kept), true);
  // Another document in the same view is its own.
  assert.equal(drawsAnew(10, 8, 2, kept), true);
});

test("drawings run one at a time, and one asked for meanwhile runs once more after, however often it was asked", async () => {
  const order: string[] = [];
  let free: (() => void)[] = [];
  const draw = latestOnly(async () => {
    const n = order.filter((x) => x.startsWith("start")).length + 1;
    order.push(`start ${n}`);
    await new Promise<void>((done) => free.push(done));
    order.push(`end ${n}`);
  });
  const first = draw();
  const [second, third] = [draw(), draw()];
  assert.equal(second, first, "asked while it runs: the same wait");
  assert.equal(third, first);
  assert.deepEqual(order, ["start 1"]);
  free.shift()!();
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(order, ["start 1", "end 1", "start 2"], "asked twice meanwhile, drawn once more");
  free.shift()!();
  await first;
  assert.deepEqual(order, ["start 1", "end 1", "start 2", "end 2"]);
  // Done: the next one starts at once, and a drawing that fails does not stop the ones after it.
  free = [];
  const failing = latestOnly(async () => {
    order.push("fails");
    throw new Error("no");
  });
  await assert.rejects(failing());
  await assert.rejects(failing());
  assert.deepEqual(order.slice(-2), ["fails", "fails"]);
});

test("a tick box or a slider is no box typed in: Ctrl+Z after one is the document's", () => {
  for (const no of ["checkbox", "radio", "range", "button"]) assert.match(TYPING, new RegExp(`:not\\(\\[type=${no}\\]\\)`));
  assert.match(TYPING, /textarea/);
  assert.doesNotMatch(TYPING, /select/);
});

test("both viewers edit through the one panel, and a tab that closes lets its documents go", () => {
  const file = readFileSync("src/features/legacy/MeshFile.tsx", "utf8");
  const row = readFileSync("src/features/ModelViewer.tsx", "utf8");
  const panel = readFileSync("src/features/legacy/MeshEdit.tsx", "utf8");
  // The file's own tab opens the document by its entry, a row's tab by the path the row names: the same panel.
  assert.match(file, /<MeshEdit archiveId=\{archiveId\} file=\{\{ entry \}\} holder=\{doc\.holder\} modelId=\{doc\.modelId\} shown=\{doc\.shown\}/);
  assert.match(row, /<MeshEdit key=\{file\} archiveId=\{moves\.archiveId\} file=\{\{ path: file \}\} holder=\{tabKey\} modelId=\{info\.modelId\} shown=\{\(\) => void reshow\(\)\}/);
  // Each view draws the document anew in place, never by opening the model again, one drawing at a time; under a
  // clip the clip's time is posed again and no rest pose is drawn over it.
  const own = readFileSync("src/features/legacy/LegacyModel.tsx", "utf8");
  assert.match(own, /latestOnly\(async \(\) => \{\s+try \{\s+setInfo\(await meshDocApi\.reshow\(id\)\);\s+setBuffers\(await api\.modelFrame\(id, null\)\);\s+drawn\.current = null;/);
  assert.match(row, /latestOnly\(async \(\) => \{\s+if \(!moves\) return;\s+if \(moved\) return setRedrawn\(\(n\) => n \+ 1\);/);
  assert.match(row, /meshDocApi\.reshowParts\(info\.modelId, moves\.archiveId, moves\.parts\)/);
  assert.match(row, /<RowModel [^\n]* drawn=\{redrawn\} \/>/);
  assert.match(readFileSync("src/features/legacy/RowModel.tsx", "utf8"), /<ClipBar of=\{`\$\{modelId\}:\$\{name\}`\} draw=\{draw\} drawn=\{drawn\} starts=\{picked\?\.plays\} \/>/);
  assert.match(panel, /if \(docId !== undefined && revision !== undefined && drawsAnew\(modelId, docId, revision\)\) shown\(\);/);
  // A row is read again as its documents stand when its tab is shown, and for a change of any of its files made in
  // the view beside it, whichever file is chosen in the inspector.
  assert.match(row, /if \(!animated && !moved\) void \(files\.length \? reshow\(\) : show\(null\)\.catch\(\(\) => undefined\)\);/);
  assert.match(row, /if \(e\.archiveId === moves\.archiveId && drawsAnew\(info\.modelId, e\.docId, e\.revision\)\) void reshow\(\);/);
  // What goes into the change list or a file is asked of the document alone: the panel sends no bytes and no edit with it.
  assert.match(panel, /meshDocApi\.stage\(id, client\)/);
  assert.match(panel, /meshDocApi\.saveAs\(view\.docId, target\)/);
  assert.match(panel, /keepChanges\(answer\.client, holder\)/);
  // An answer is noted before the panel asks whether it is still on screen: a tab closed or put behind meanwhile
  // still says what closing it would lose.
  assert.match(panel, /if \(!next\) return next;\s+noted\(next\);\s+reopened\.current = 0;\s+if \(live\.current\) \{/);
  assert.match(readFileSync("src/features/legacy/meshDocWatch.ts", "utf8"), /noteDoc\(doc, undefined, \(holder\) => tabs\.has\(holder\)\)\.forEach\(settle\);/);
  // A document that is gone is opened again once, not over and over.
  assert.match(panel, /e\.code === "not_found" && reopened\.current\+\+ < 1\) return setOpened/);
  // The boxes are emptied only once the step is made or the document started over, and only of what was made.
  assert.match(panel, /const next = await meshDocApi\.apply\(docId, step\);\s+empty\(made\);/);
  assert.match(panel, /const next = await meshDocApi\.startOver\(view\.docId\);\s+empty\(made\);/);
  assert.match(panel, /if \(made !== undefined && JSON\.stringify\(held\.get\(boxesKey\) \?\? NO_RESHAPE\) !== made\) return;/);
  // Steps or typing that would be lost are asked about before the document starts over.
  assert.match(panel, /if \(!view\.changed && nothing\) return again\(\);\s+useApp\.getState\(\)\.askConfirm/);
  // Empty boxes on a panel that asked for no preview leave another view's preview alone; that it asked is kept with
  // the boxes, so the panel that takes its place takes the preview away. A step is not previewed on top of itself.
  assert.match(panel, /if \(!wanted && !held\.get\(previewedKey\)\) return;/);
  assert.match(panel, /window\.clearTimeout\(waiting\.current\); \/\/ the step is what was typed/);
  // Read as another kind of mesh, the panel is away: Save all is told why, and does not wait for a save that never comes.
  assert.match(file, /useSaver\(away \? doc\.holder : null, async \(say\) => !pendingOf\(doc\?\.holder \?\? ""\) \|\|/);
  // Save all has a save to run in this tab, and keys wait for a change that runs.
  assert.match(panel, /useSaver\(view && !busy \? holder : null, saver\);/);
  assert.match(panel, /if \(!busyNow\.current\) keys\.current\[what\]\(\);/);
  const store = readFileSync("src/stores/app.ts", "utf8");
  // A closing model tab is let go in the backend whether or not a document of it is known here (one may still be
  // opening), and the tab left alone on its steps says so in the same go.
  assert.match(store, /pending = withSaid\(pending, letGoModelDocs\(t\.key, t\.asset\?\.type === "model" && tab\.kind !== "archive"\)\);/);
  assert.match(store, /const pending = withSaid\(s\.pending, letGoModelDocs\(key, tab\.asset\?\.type === "model"\)\);/);
  assert.match(store, /if \(reset\) for \(const t of get\(\)\.tabs\) if \(!has\(t\.key\)\) letGoModelDocs\(t\.key, t\.asset\?\.type === "model"\);/);
  assert.match(store, /const pendingAssets = assetTabs\.filter\(\(t\) => get\(\)\.pending\[t\.key\] && !keptByOthers\(t\.key, closing\)\);/);
  // A project opened from Home asks before it closes the tabs of files opened from a client, with or without a project open.
  assert.match(readFileSync("src/features/Welcome.tsx", "utf8"), /switchProject\(async \(\) => \(view = await api\.projectOpen\(dir\)\), undefined, true\)/);
  assert.match(store, /: losses\(0, Object\.keys\(pending\)\.filter\(goes\)\.length\);/);
  // A tab closed while its document opens lets it go itself.
  assert.match(panel, /if \(useApp\.getState\(\)\.tabs\.some\(\(t\) => t\.key === holder\)\) return doc;\s+\/\/[^\n]+\s+void meshDocApi\.release\(holder\)/);
  // Letting go takes what was typed into the tab's boxes with it: a tab opened later under the same key starts clean.
  const docs = readFileSync("src/stores/assetDocs.ts", "utf8");
  assert.match(docs, /if \(k\.startsWith\(prefix\)\) held\.delete\(k\);\s+const \{ others \} = forgetHolder\(key\);\s+if \(inBackend\) void meshDocApi\.release\(key\)/);
  // The documents look at a change list whenever it changes, shown or not.
  assert.match(readFileSync("src/features/legacy/meshDocWatch.ts", "utf8"), /if \(lists\[id\] !== before\[id\] && hasDocs\(id\)\) void meshDocApi\.look\(id\)/);
});
