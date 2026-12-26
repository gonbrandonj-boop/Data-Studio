// What is typed into the clip panel becomes a step, or the words of why it is none (clipSteps.ts).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { amountOf, frameAt, keyOf, retimeOf, secondsOf, trimOf, wholeOf, spanLines, spanTyped, type SpanSeen } from "../../src/lib/legacy/clipSteps.ts";

test("a typed frame is a whole number of 0 or more, and a typed amount a number", () => {
  assert.equal(wholeOf(" 12 "), 12);
  for (const no of ["", "-1", "1.5", "1e3", "twelve", "0x10"]) assert.equal(wholeOf(no), null, no);
  assert.equal(amountOf(""), 0);
  assert.equal(amountOf("-7.5"), -7.5);
  assert.equal(amountOf("0,25"), 0.25);
  assert.equal(amountOf(".5"), 0.5);
  for (const no of ["abc", "1e3", "--1", "1.2.3", "Infinity", "NaN"]) assert.equal(amountOf(no), null, no);
});

test("frames and seconds follow the game's 30 frames a second", () => {
  assert.equal(secondsOf(30), 1);
  assert.equal(secondsOf(10), 0.33);
  assert.equal(frameAt(0.5, 40), 15);
  assert.equal(frameAt(9, 40), 40);
  assert.equal(frameAt(-1, 40), 0);
});

test("a trim keeps frames that are in the clip, the first before the last", () => {
  assert.deepEqual(trimOf("5", "15", 20), { op: "trim", first: 5, last: 15 });
  assert.match(trimOf("5", "21", 20) as string, /no frame 21/);
  assert.match(trimOf("9", "9", 20) as string, /before the last/);
  assert.match(trimOf("0", "20", 20) as string, /nothing would be cut/);
  assert.match(trimOf("", "20", 20) as string, /whole numbers/);
});

test("a retime names another last frame of 1 or more", () => {
  assert.deepEqual(retimeOf("40", 20), { op: "retime", last: 40 });
  assert.match(retimeOf("20", 20) as string, /already/);
  assert.match(retimeOf("0", 20) as string, /1 or more/);
  assert.match(retimeOf("9", 0) as string, /one frame/);
});

test("a key names a bone and a frame of the clip and a turn or a move", () => {
  assert.deepEqual(keyOf("1", "4", ["", "25", ""], ["0", "0.5", ""], 20, 2), { op: "key", bone: 1, frame: 4, turned: [0, 25, 0], moved: [0, 0.5, 0] });
  assert.match(keyOf("2", "4", ["", "25", ""], ["", "", ""], 20, 2) as string, /from 0 to 1/);
  assert.match(keyOf("0", "21", ["", "25", ""], ["", "", ""], 20, 2) as string, /from 0 to 20/);
  assert.match(keyOf("0", "4", ["x", "", ""], ["", "", ""], 20, 2) as string, /degrees/);
  assert.match(keyOf("0", "4", ["", "", ""], ["", "up", ""], 20, 2) as string, /A move is a number/);
  assert.match(keyOf("0", "4", ["", "", ""], ["", "0", ""], 20, 2) as string, /neither/);
  assert.match(keyOf("0", "0", ["1", "", ""], ["", "", ""], 20, 0) as string, /no bone/);
});

test("a part to retime is three whole numbers that name a part and another length for it", () => {
  assert.deepEqual(spanTyped("10", "20", "30", 40, true), { first: 10, last: 20, frames: 30 });
  assert.equal(spanTyped("10", "", "30", 40, true), "The part's first and last frame are whole numbers.");
  assert.equal(spanTyped("10", "41", "30", 40, true), "The clip's last frame is 40: there is no frame 41.");
  assert.equal(spanTyped("20", "20", "30", 40, true), "The part's first frame comes before its last.");
  assert.equal(spanTyped("10", "20", "x", 40, true), "The new length is a whole number of frames.");
  assert.match(spanTyped("10", "20", "0", 40, true) as string, /1 frame or more/);
  assert.equal(spanTyped("10", "20", "10", 40, true), "Frames 10 to 20 are 10 frames apart already.");
  // A clip without a signature: two frames or more, said before anything is counted.
  assert.match(spanTyped("10", "20", "1", 40, false) as string, /two frames apart or more/);
  assert.deepEqual(spanTyped("10", "20", "1", 40, true), { first: 10, last: 20, frames: 1 });
});

test("what retiming a part does is said line by line: the keys outside, the ends, the keys in it, what is lost", () => {
  const safe: SpanSeen = { lastFrame: 40, end: 30, bones: 3, keysBefore: 5, keysInside: 4, keysAfter: 4, keyedAtFirst: 1, keyedAtLast: 1, endsSet: 6, rounded: 0, merged: 0, mergedBones: 0, anew: 0, off: 0, notes: [], lossy: null };
  assert.deepEqual(spanLines(10, 20, safe), [
    "The part ends at frame 30 afterwards and the clip at frame 40: 41 frames, 1.33 s.",
    "5 keys before frame 10 stay where they are; 4 keys after frame 20 move along unchanged.",
    "1 of 3 bones has a key on frame 10, 1 on frame 20. 6 keys are set at the two ends, holding the pose a bone has there now.",
    "4 keys in the part: 0 go to the nearer of two frames, 0 land on a frame another key of the bone lands on.",
    "Every key keeps the pose it holds, and the game shows the same motion on every whole frame.",
  ]);
  const lossy = spanLines(2, 10, { ...safe, bones: 1, keysBefore: 1, keysAfter: 1, rounded: 1, merged: 12, mergedBones: 1, anew: 1, off: 1, lossy: "12 keys" });
  assert.equal(lossy[1], "1 key before frame 2 stays where it is; 1 key after frame 10 moves along unchanged.");
  assert.equal(lossy[3], "4 keys in the part: 1 goes to the nearer of two frames, 12 land on a frame another key of the bone lands on.");
  assert.equal(lossy[4], "1 of 1 bone gets new keys over the whole clip, because its own keys, moved, would not show the same motion.");
  assert.equal(lossy[5], "The game would not pose 1 of 1 bone as before on every whole frame.");
  assert.equal(lossy.length, 6);
});

test("the panel counts before it makes, and a step that loses something waits for its box", () => {
  const panel = readFileSync(new URL("../../src/features/legacy/ClipSpan.tsx", import.meta.url), "utf8");
  // Counted by the document on the clip as it is now, and an older answer is not shown for newer numbers.
  assert.match(panel, /clipDocApi\.spanSeen\(doc\.docId, first, last, frames\)/);
  assert.match(panel, /`\$\{doc\.docId\}:\$\{doc\.revision\}:/);
  assert.match(panel, /asked\.current === key && setCounted/);
  // Made only once counted, and where something is lost only after the box was ticked; other numbers untick it.
  assert.match(panel, /const ready = !!part && !!seen && \(!seen\.lossy \|\| ahead\);/);
  assert.match(panel, /lossy: !!seen\.lossy && ahead/);
  assert.match(panel, /asked\.current = key;\s+setAhead\(false\);/);
  // Numbers typed while the step was made stay in their boxes.
  assert.match(panel, /const sent = texts\.current;\s+void step\([^\n]*\.then\(\(ok\) => ok && sent === texts\.current && \(setFirst\(""\)/);
  const rust = readFileSync(new URL("../../crates/studio-art/src/edit/clip.rs", import.meta.url), "utf8");
  assert.match(rust, /Span \{\s+first: u32,\s+last: u32,\s+frames: u32,\s+#\[serde\(default\)\]\s+lossy: bool,/);
});
