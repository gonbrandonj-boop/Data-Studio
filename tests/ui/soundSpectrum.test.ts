// The sound editor's spectrum and levels (src/features/sound/spectrum.ts): a pure tone lands in its own bin at its own
// level, the picture's heights and pitches are each other's reverse, and the levels are of the samples.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { dbText, fft, FFT_SIZE, FLOOR_DB, hann, heightOf, hertzAt, hertzText, levelAt, levelsOf, pitchMarks, shadeOf, spectrumOf, TOP_DB } from "../../src/features/sound/spectrum.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const tone = (hertz: number, rate: number, seconds: number, level = 1) => Float32Array.from({ length: Math.round(rate * seconds) }, (_, i) => level * Math.sin((2 * Math.PI * hertz * i) / rate));

test("the transform finds a tone in its bin and refuses a length that is no power of two", () => {
  const n = 64, re = new Float32Array(n), im = new Float32Array(n);
  for (let i = 0; i < n; i++) re[i] = Math.cos((2 * Math.PI * 5 * i) / n);
  fft(re, im);
  const size = Array.from(re, (r, i) => Math.hypot(r, im[i]!));
  assert.ok(Math.abs(size[5]! - n / 2) < 1e-3 && Math.abs(size[n - 5]! - n / 2) < 1e-3, "a cosine of 5 turns is bins 5 and 59");
  assert.ok(size.every((v, i) => i === 5 || i === n - 5 || v < 1e-3));
  assert.throws(() => fft(new Float32Array(48), new Float32Array(48)), /power of two/);
  const w = hann(8);
  assert.ok(Math.abs(w[0]!) < 1e-6 && Math.abs(w[7]!) < 1e-6 && w[3]! > 0.9, "the window is closed at both ends");
});

test("a full-scale tone reads near 0 dB at its pitch and far lower away from it", () => {
  const rate = 22050, s = spectrumOf(tone(1000, rate, 1), rate);
  assert.equal(s.bins, FFT_SIZE / 2);
  assert.ok(s.columns > 1 && s.columns <= 640);
  const at = heightOf(1000, rate)!;
  const here = levelAt(s, Math.floor(s.columns / 2), at - 0.01, at + 0.01);
  assert.ok(here > -3 && here <= 0.5, `the tone itself: ${here}`);
  const away = heightOf(6000, rate)!;
  assert.ok(levelAt(s, Math.floor(s.columns / 2), away - 0.01, away + 0.01) < -60, "nothing at 6 kHz");
  // Half as loud is 6 dB down.
  const half = spectrumOf(tone(1000, rate, 1, 0.5), rate);
  assert.ok(Math.abs(levelAt(half, 10, at - 0.01, at + 0.01) - (here - 6.02)) < 0.3);
  // Shorter than one window: one slice, and silence reads as the floor.
  assert.equal(spectrumOf(new Float32Array(100), rate).columns, 1);
  assert.ok(levelAt(spectrumOf(new Float32Array(4096), rate), 0, 0, 1) <= -139);
});

test("heights and pitches are each other's reverse, and the marks are the ones the sound can hold", () => {
  const rate = 22050;
  assert.equal(hertzAt(0, rate), rate / 2);
  assert.ok(Math.abs(hertzAt(1, rate) - 60) < 1e-6);
  for (const h of [125, 1000, 4000, 8000]) assert.ok(Math.abs(hertzAt(heightOf(h, rate)!, rate) - h) < 1e-6);
  assert.equal(heightOf(12000, rate), null, "over half the rate");
  assert.deepEqual(pitchMarks(22050), [125, 500, 1000, 2000, 4000, 8000]);
  assert.deepEqual(pitchMarks(8000), [125, 500, 1000, 2000]);
  assert.deepEqual([hertzText(125), hertzText(1000), hertzText(2500), hertzText(11025)], ["125 Hz", "1 kHz", "2.5 kHz", "11 kHz"]);
});

test("the colours run from nothing to full between the floor and the top", () => {
  assert.equal(shadeOf(FLOOR_DB - 20)[3], 0, "under the floor nothing is drawn");
  assert.equal(shadeOf(TOP_DB + 5)[3], 255);
  const mid = shadeOf((FLOOR_DB + TOP_DB) / 2);
  assert.ok(mid[3] > 0 && mid[3] < 255 && mid.every((v) => Number.isInteger(v)));
});

test("the levels are of every channel's samples", () => {
  const l = levelsOf([Float32Array.of(0.5, -0.5, 0.5, -0.5), Float32Array.of(0, 0, 0, -1)]);
  assert.ok(Math.abs(l.peakDb) < 1e-9, "the largest sample of any channel, by size");
  assert.ok(Math.abs(l.rmsDb - 20 * Math.log10(Math.sqrt(2 / 8))) < 1e-6);
  assert.deepEqual(levelsOf([new Float32Array(8)]), { peakDb: -Infinity, rmsDb: -Infinity });
  assert.deepEqual([dbText(-4.66), dbText(0), dbText(-Infinity)], ["−4.7 dB", "0.0 dB", "silent"]);
});

test("the editor draws the spectrum from the samples the waveform is drawn from, and opens no device to decode", () => {
  const editor = read("src/features/AudioEditor.tsx");
  assert.match(editor, /new OfflineAudioContext\(1, 1, rate >= 8000 && rate <= 96000 \? rate : 44100\)/);
  assert.doesNotMatch(editor, /new AudioContext\(/);
  assert.match(editor, /setWave\(\{ first: chans\[0\]!, rate: buffer\.sampleRate, channels: chans\.length, levels: levelsOf\(chans\) \}\)/);
  assert.match(editor, /\{spectrum && wave && <div className="mt-3"><SpectrumView samples=\{wave\.first\} rate=\{wave\.rate\}/);
  assert.match(editor, /if \(event\.key === " "\) \(event\.preventDefault\(\), toggle\(\)\);/);
  assert.match(editor, /loop=\{loop && !part /, "the whole sound plays round by the element; a part by the play head's own loop");
  const view = read("src/features/sound/SpectrumView.tsx");
  assert.match(view, /<canvas ref=\{canvas\} role="img" aria-label=\{says\} \/>/);
  assert.match(view, /Source\{channels > 1 \? " · channel 1" : ""\}/, "it says what it is of");
});
