// A sound's trim and level as typed: the recipe sent, why a recipe is not one, and the words for what a sound holds.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { builtLine, clippedText, facts, marksText, msOf, peakText, sameShape, shapeOf, type Levels } from "../../src/features/legacy/shapeRules.ts";

const sound = (over: Partial<Levels> = {}): Levels => ({
  channels: 1, sampleRate: 22050, bits: 16, frames: 50820, milliseconds: 2304, peakDb: -6.24, fullScale: 0, clipped: 0, seam: 0.04, cues: 0, loops: 0, ...over,
});
const typed = (from: string, to: string, level = false, peak = "-1") => ({ from, to, level, peak });

test("a time is seconds, with or without minutes, to the millisecond", () => {
  assert.equal(msOf(""), null);
  assert.equal(msOf(" 1.25 "), 1250);
  assert.equal(msOf("1,25"), 1250);
  assert.equal(msOf("0:01.25"), 1250);
  assert.equal(msOf("2:00"), 120000);
  assert.equal(msOf(".5"), 500);
  assert.ok(Number.isNaN(msOf("1.2.3")));
  assert.ok(Number.isNaN(msOf("-1")));
  assert.ok(Number.isNaN(msOf("abc")));
});

test("nothing typed, or the whole sound, asks for nothing", () => {
  assert.equal(shapeOf(typed("", ""), 2304), null);
  assert.equal(shapeOf(typed("0", "2.304"), 2304), null);
  assert.equal(shapeOf(typed("0", "99"), 2304), null, "an end past the sound's keeps it to its end");
});

test("the recipe is the part kept and the level, in the backend's units", () => {
  assert.deepEqual(shapeOf(typed("0.5", "2"), 2304), { fromMs: 500, toMs: 2000, peakDb: null });
  assert.deepEqual(shapeOf(typed("", "", true, "-1"), 2304), { fromMs: 0, toMs: null, peakDb: -1 });
  assert.deepEqual(shapeOf(typed("0.1", "", true, "−3,5"), 2304), { fromMs: 100, toMs: null, peakDb: -3.5 });
  assert.deepEqual(shapeOf(typed("", "", true, "0"), 2304), { fromMs: 0, toMs: null, peakDb: 0 });
  // The level's box is ignored while its tick is off.
  assert.deepEqual(shapeOf(typed("1", "", false, "nonsense"), 2304), { fromMs: 1000, toMs: null, peakDb: null });
});

test("a recipe that cannot be done says why", () => {
  assert.match(shapeOf(typed("x", ""), 2304) as string, /seconds from the sound's start/);
  assert.match(shapeOf(typed("3", ""), 2304) as string, /2\.304 s long: nothing would be left from 3 s on/);
  assert.match(shapeOf(typed("1", "1"), 2304) as string, /after its start/);
  assert.match(shapeOf(typed("1", "0.5"), 2304) as string, /after its start/);
  for (const peak of ["1", "-61", "", "loud"]) assert.match(shapeOf(typed("", "", true, peak), 2304) as string, /from 0 dB \(full scale\) down to -60 dB/, peak);
});

test("what a sound holds is said plainly", () => {
  assert.equal(peakText(-6.24), "−6.2 dB");
  assert.equal(peakText(0), "0.0 dB");
  assert.equal(peakText(null), "silent");
  assert.equal(clippedText(sound()), "Nothing at full scale");
  assert.equal(clippedText(sound({ fullScale: 2 })), "2 samples at full scale, none in a row: not cut off");
  assert.match(clippedText(sound({ fullScale: 9, clipped: 1 })), /^1 stretch at full scale: the sound was too loud/);
  assert.equal(marksText(sound()), null);
  assert.match(marksText(sound({ cues: 2, loops: 1 })) ?? "", /^2 cue points and 1 loop of a sound editor\. The game does not read them/);
  assert.deepEqual(facts(sound()).map((f) => f[0]), ["Length", "Loudest sample", "Full scale", "End back to start"]);
  assert.equal(facts(sound())[0]![1], "2.30 s, 50,820 samples at 22,050 Hz");
  assert.equal(facts(sound({ channels: 2 }))[0]![1], "2.30 s, 50,820 samples at 22,050 Hz, for each of 2 channels");
  assert.equal(facts(sound())[3]![1], "4% of full scale");
  assert.equal(facts(sound({ cues: 1 })).length, 5);
  assert.equal(builtLine(sound({ milliseconds: 1800, peakDb: -1 })), "1.80 s, loudest sample −1.0 dB");
});

test("Build is offered only for a recipe other than the one built", () => {
  assert.ok(sameShape(null, null));
  assert.ok(sameShape({ fromMs: 1, toMs: null, peakDb: -1 }, { fromMs: 1, toMs: null, peakDb: -1 }));
  assert.ok(!sameShape({ fromMs: 1, toMs: null, peakDb: -1 }, { fromMs: 1, toMs: 5, peakDb: -1 }));
  assert.ok(!sameShape({ fromMs: 1, toMs: null, peakDb: -1 }, null));
});

test("the sound editor shows the panel for a sound written back here, and a refusal stays on the page", () => {
  const editor = readFileSync("src/features/AudioEditor.tsx", "utf8");
  assert.match(editor, /\{!readOnly\(info\) && <SoundShape info=\{info\} after=\{after\} range=\{range\} setRange=\{setRange\} onBase=\{setBase\} \/>\}/);
  const panel = readFileSync("src/features/legacy/SoundShape.tsx", "utf8");
  assert.match(panel, /invoke<SoundLevels>\("legacy_sound_levels", \{ soundId \}\)/);
  assert.match(panel, /invoke<\{ notes: string\[\] \}>\("legacy_sound_shape", \{ soundId, shape: next \}\)/);
  assert.match(panel, /role="status" aria-live="polite">\{refusal \?\? why\}/);
});
