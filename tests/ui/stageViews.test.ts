// The record stage's saved views (Direction D v31's camera bookmarks): four places of the camera kept per model until
// the studio is closed; nothing is written anywhere.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { keepView, MODELS_KEPT, VIEW_SLOTS, viewCount, viewSaid, viewSlotOf, viewsKey, viewsOf, type KeptView } from "../../src/features/record/stageViews.ts";

const view = (turn: number): KeptView => ({ view: { at: [0, 1, 2], to: [0, 0, 0], turn }, says: viewSaid(120), picture: null });

test("a model has four places for the camera, each its own, and none of another model's", () => {
  const sword = viewsKey(3, ["a.3DO"])!, other = viewsKey(4, ["a.3DO"])!;
  assert.notEqual(sword, other, "a file of the same name in another client has its own views");
  assert.notEqual(viewsKey(3, ["body.3DC", "armor1.3DC"]), viewsKey(3, ["body.3DC", "armor2.3DC"]), "the same body in other clothes too");
  assert.equal(viewsKey(3, []), null, "nothing drawn: no views");
  assert.deepEqual(viewsOf(null), [null, null, null, null]);
  assert.equal(viewsOf(sword).length, VIEW_SLOTS);
  assert.equal(viewCount(viewsOf(sword)), 0);

  keepView(sword, 1, view(0.5));
  keepView(sword, 3, view(1.5));
  assert.deepEqual(viewsOf(sword).map((v) => v?.view.turn ?? null), [null, 0.5, null, 1.5]);
  assert.equal(viewCount(viewsOf(sword)), 2);
  assert.equal(viewCount(viewsOf(other)), 0);
  keepView(sword, 1, view(0.75));
  assert.equal(viewsOf(sword)[1]!.view.turn, 0.75, "kept again in the same place: the new one");
  for (const bad of [-1, 4, 1.5, NaN]) assert.equal(viewCount(keepView(sword, bad, view(9))), 2, "a place that does not exist changes nothing");
  keepView(sword, 1, null);
  keepView(sword, 3, null);
  assert.equal(viewCount(viewsOf(sword)), 0);
  assert.equal(viewSaid(120), "120 %");
  assert.equal(viewSaid(null), "As it stood");
});

test("only so many models' views are held: the one left alone longest goes first", () => {
  for (let i = 0; i <= MODELS_KEPT; i++) keepView(`m${i}`, 0, view(i));
  assert.equal(viewCount(viewsOf("m0")), 0, "the first one went");
  assert.equal(viewCount(viewsOf("m1")), 1);
  keepView("m1", 2, view(7)); // used again: now the newest
  keepView("extra", 0, view(1));
  assert.equal(viewCount(viewsOf("m1")), 2, "the one just used stays");
  assert.equal(viewCount(viewsOf("m2")), 0);
  for (let i = 0; i <= MODELS_KEPT; i++) keepView(`m${i}`, 0, null), keepView(`m${i}`, 2, null);
  keepView("extra", 0, null);
});

test("Shift with 1 to 4 is a view's place by where the key is, never by the sign it types", () => {
  assert.equal(viewSlotOf("Digit1", true), 0);
  assert.equal(viewSlotOf("Digit4", true), 3);
  assert.equal(viewSlotOf("Numpad2", true), 1);
  assert.equal(viewSlotOf("Digit5", true), null);
  assert.equal(viewSlotOf("Digit1", false), null, "without Shift the digit is a side");
  assert.equal(viewSlotOf("KeyB", true), null);
});

test("the tools keep, come back and let go through the viewport's own camera; nothing is written", () => {
  const tools = readFileSync("src/features/record/StageTools.tsx", "utf8");
  const hook = readFileSync("src/features/record/useStageViews.ts", "utf8");
  const port = readFileSync("src/components/ModelViewport.tsx", "utf8");
  assert.match(port, /handle\.current = \{\n\s+fit, face, snapshot, picture, zoomTo, camera, setCamera, axes, turn, setTurn, spin: setTurning, nudge, setLens, aimAt,\n/);
  assert.match(port, /if \(!c \|\| !\(c\.fitted > 0\) \|\| !\[\.\.\.to\.at, \.\.\.to\.to, to\.turn\]\.every\(Number\.isFinite\)\) return;/, "a view that is no place moves nothing");
  assert.match(hook, /const at = view\.current\?\.camera\(\) \?\? null;\n      if \(!at\) return false;/, "nothing drawn: nothing kept");
  assert.doesNotMatch(hook + readFileSync("src/features/record/stageViews.ts", "utf8"), /localStorage|invoke\(|api\./, "kept in memory alone");
  assert.match(tools, /if \(p\.views && p\.zoom !== null && \(slot !== null \|\| \(!e\.shiftKey && e\.key\.toLowerCase\(\) === "b"\)\)\) \{/, "its keys are the stage's own, with a model drawn");
  assert.match(tools, /if \(e\.shiftKey && slot !== null\) return; \/\/ never a side/);
  assert.match(tools, /onClick=\{\(\) => \(letGo === i \? \(p\.views!\.drop\(i\), setLetGo\(null\)\) : setLetGo\(i\)\)\}/, "a view is let go on the second press");
  assert.match(readFileSync("src/features/record/RecordStage.tsx", "utf8"), /viewsKey\(archiveId, drawn\.map\(\(d\) => d\.mesh\)\)/, "by the client and every file drawn");
});
