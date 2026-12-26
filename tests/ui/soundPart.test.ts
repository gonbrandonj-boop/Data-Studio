// The part of a sound chosen on its timeline: one thing with Trim and level's two boxes, counted as the backend cuts.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { crossed, dragged, edgeAt, frameAt, framesOf, left, moved, msAt, partBetween, partOf, partText, resized, spanOf, typedOf } from "../../src/features/sound/part.ts";
import { shapeOf } from "../../src/features/legacy/shapeRules.ts";

const src = (path: string) => readFileSync(new URL(`../../src/${path}`, import.meta.url), "utf8");

test("half a second of a 22,050 Hz sound is 11,025 samples, the start kept and the end not", () => {
  assert.equal(framesOf({ fromMs: 100, toMs: 600 }, 22050, 50820, 2304), 11025);
  assert.equal(frameAt(100, 22050), 2205);
  assert.equal(framesOf({ fromMs: 0, toMs: 1 }, 22050, 50820, 2304), 22);
  assert.equal(framesOf({ fromMs: 2000, toMs: 9000 }, 22050, 50820, 2304), 50820 - 44100, "a part ends where the sound does");
  assert.equal(partText({ fromMs: 100, toMs: 600 }, 22050, 50820, 2304), "0.100 – 0.600 s · 0.500 s · 11,025 samples");
});

test("a part that runs to the sound's end holds its last samples too, as Build keeps them", () => {
  // 50,820 samples at 22,050 Hz are 2,304 whole milliseconds and a little more: the end of the sound is past the
  // sample 2,304 ms falls on, and a recipe with no end keeps every sample.
  assert.equal(frameAt(2304, 22050), 50803);
  assert.equal(framesOf({ fromMs: 100, toMs: 2304 }, 22050, 50820, 2304), 50820 - 2205);
  assert.equal(framesOf({ fromMs: 100, toMs: 2303 }, 22050, 50820, 2304), frameAt(2303, 22050) - 2205);
});

test("a held edge or a part being moved waits for the pointer to leave the press, as a new part does", () => {
  assert.ok(!left(100, 103));
  assert.ok(left(100, 104));
  assert.ok(left(100, 95));
});

test("a press that does not move is a click, a drag either way is the same part", () => {
  assert.equal(dragged(100, 102, 1000, 2304), null);
  assert.deepEqual(dragged(100, 500, 1000, 2000), { fromMs: 200, toMs: 1000 });
  assert.deepEqual(dragged(500, 100, 1000, 2000), { fromMs: 200, toMs: 1000 });
  assert.deepEqual(dragged(900, 1400, 1000, 2000), { fromMs: 1800, toMs: 2000 }, "a drag past the end stops at it");
  assert.equal(msAt(250, 0, 2000), 0, "a timeline with no width has no time under a point");
});

test("a part is never inverted or empty, and stays inside the sound", () => {
  assert.deepEqual(partBetween(700, 700, 2000), { fromMs: 700, toMs: 701 });
  assert.deepEqual(partBetween(2000, 2000, 2000), { fromMs: 1999, toMs: 2000 });
  assert.equal(partBetween(0, 0, 0), null);
  assert.deepEqual(resized({ fromMs: 200, toMs: 800 }, "from", 950, 2000), { fromMs: 799, toMs: 800 });
  assert.deepEqual(resized({ fromMs: 200, toMs: 800 }, "to", 50, 2000), { fromMs: 200, toMs: 201 });
  assert.deepEqual(resized({ fromMs: 200, toMs: 800 }, "to", 5000, 2000), { fromMs: 200, toMs: 2000 });
});

test("moving a part keeps its length and stops at the ends", () => {
  assert.deepEqual(moved({ fromMs: 200, toMs: 800 }, 300, 2000), { fromMs: 500, toMs: 1100 });
  assert.deepEqual(moved({ fromMs: 200, toMs: 800 }, -900, 2000), { fromMs: 0, toMs: 600 });
  assert.deepEqual(moved({ fromMs: 200, toMs: 800 }, 9000, 2000), { fromMs: 1400, toMs: 2000 });
});

test("a press near an edge takes hold of the nearer one", () => {
  const part = { fromMs: 200, toMs: 800 };
  assert.equal(edgeAt(part, 103, 1000, 2000), "from");
  assert.equal(edgeAt(part, 396, 1000, 2000), "to");
  assert.equal(edgeAt(part, 250, 1000, 2000), null);
  assert.equal(edgeAt({ fromMs: 500, toMs: 501 }, 251, 1000, 2000), "to", "of two edges in one place, the one the pointer is past");
});

test("the boxes and the timeline name the same part, and the recipe sent is the one they name", () => {
  const length = 2304;
  for (const part of [{ fromMs: 100, toMs: 600 }, { fromMs: 0, toMs: 600 }, { fromMs: 100, toMs: length }]) {
    const typed = typedOf(part, length);
    assert.deepEqual(partOf(typed, length), part);
    const shape = shapeOf({ ...typed, level: false, peak: "-1" }, length);
    assert.deepEqual(shape, { fromMs: part.fromMs, toMs: part.toMs === length ? null : part.toMs, peakDb: null });
  }
  assert.deepEqual(typedOf(null, length), { from: "", to: "" });
  assert.equal(partOf({ from: "", to: "" }, length), null, "nothing typed is the whole sound: no part");
  assert.equal(partOf({ from: "0", to: "99" }, length), null);
  assert.equal(partOf({ from: "abc", to: "1" }, length), null);
  assert.equal(partOf({ from: "2", to: "1" }, length), null);
  assert.deepEqual(spanOf({ fromMs: 576, toMs: 1152 }, length), { left: 0.25, width: 0.25 });
});

test("the play head leaves a part only by reaching its end: a seek outside it is not an end", () => {
  const part = { fromMs: 100, toMs: 600 };
  assert.ok(crossed(part, { part, at: 590 }, 601));
  assert.ok(crossed(part, { part, at: 599.9 }, 600));
  assert.ok(!crossed(part, { part, at: 300 }, 320));
  assert.ok(!crossed(part, { part, at: 700 }, 720), "sought past the part: it plays on");
  assert.ok(!crossed(part, { part, at: 20 }, 40), "sought before the part: it plays into it");
  assert.ok(!crossed(part, null, 650), "nothing known of the frame before");
  assert.ok(!crossed(part, { part: { fromMs: 100, toMs: 900 }, at: 590 }, 601), "the part changed under the play head: no end was reached");
  assert.ok(crossed(part, { part: { fromMs: 100, toMs: 600 }, at: 590 }, 601), "the same part named again is the same part");
});

test("the sound editor draws the part from the boxes' own times, and builds nothing by a drag", () => {
  const editor = src("features/AudioEditor.tsx");
  assert.match(editor, /partOf\(range, base\.milliseconds\)/, "the part shown is the one the boxes name");
  assert.match(editor, /const next = typedOf\(part, base\.milliseconds\);/, "a drag writes the boxes");
  assert.match(editor, /setRange\(\(was\) => \(edge \? \{ \.\.\.was, \[edge\]: next\[edge\] \} : next\)\)/, "an edge taken writes its own box and leaves the other as typed");
  assert.doesNotMatch(editor, /legacy_sound_shape/, "only Trim and level's Build asks the backend for a replacement");
  const shape = src("features/legacy/SoundShape.tsx");
  assert.match(shape, /shapeOf\(\{ \.\.\.range, level: typed\.level, peak: typed\.peak \}/, "Build sends what the boxes hold");
});
