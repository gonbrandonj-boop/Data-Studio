// An effect inspected emitter by emitter: its values in words, its size without keys as the game's 0.3, which
// emitters use each texture, and which the preview leaves out.
import { test } from "node:test";
import assert from "node:assert/strict";
import { NO_KEYS_SIZE, playedOf } from "../../src/features/effectMath.ts";
import type { EditRecord } from "../../src/features/effectEdit/edits.ts";
import { PREVIEW_FACTS, colourLines, emitterGroups, leftOut, playWords, shown, sizeLines, swatch, switched, textureUse, valueOf, type EmitterView } from "../../src/features/effectInspect/inspect.ts";

const record = (over: Partial<EditRecord> = {}): EditRecord => ({
  ...{ name: [], destinationBlend: 1, sourceBlend: 4, meshIndex: -1, unknown44: 7.5, ef3RenderFields: [1, 0] },
  ...{ randomizeVelocity: [0, 1, 0], continueEmission: 3, motionMode: 2, animationLoop: 0, meshAnimation: 0, frameInterval: 0.5 },
  ...{ minimumRate: 10, maximumRate: 20, minimumLifetime: 1, maximumLifetime: 2, emissionDuration: 1, angularSpeed: 0 },
  ...{ spawnHalfExtents: [0, 0, 0], acceleration: [0, -9.8, 0], position: [1, 2, 3], minimumVelocity: [0, 0, 0], maximumVelocity: [0, 0, 0] },
  ...{ baseAxis: 9, accelerationEnabled: 1, attractionEnabled: 0, attractionTarget: [0, 0, 0], attractionStrength: 0 },
  ...{ randomSpin: 0, spinEnabled: 0, spinSpeed: 0, rotationAxis: 0, colorKeys: [], velocityKeys: [], sizeKeys: [], alternateUv: 0 },
  ...{ initialAngleAxis: 0, minimumAngleDegrees: 0, maximumAngleDegrees: 0, textureIds: [] },
  ...over,
});
const emitter = (over: Partial<EmitterView> = {}, rec: Partial<EditRecord> = {}): EmitterView => ({
  index: 0, name: { text: "spark" }, draw: "billboard", emission: "rate", mesh: null, lifetimeRange: [1, 2], textureFrames: [0, 2, 0, null],
  blend: { source: 4, destination: 1, sourceName: "SRCALPHA", destinationName: "ONE", drawnAs: ["SRCALPHA", "ONE"], additive: true },
  depthWrite: false, groundProjection: false, record: record(rec), warnings: [], ...over,
});
const lineOf = (e: EmitterView, title: string, label: string, signature = "EFT") => emitterGroups(e, signature).find((g) => g.title === title)?.lines.find(([l]) => l === label);

test("an emitter without size keys says the game's own 0.3 and where the game proves it", () => {
  const [line] = sizeLines(record());
  assert.equal(NO_KEYS_SIZE, 0.3);
  assert.match(line![1], /^0\.3 world units across/);
  assert.match(line![2]!, /0\.15 to each side/);
  assert.match(line![2]!, /0x5906a7/);
  const keyed = sizeLines(record({ sizeKeys: [{ minimum: 1, maximum: 1, time: 0 }, { minimum: 2, maximum: 4, time: 0.5 }] }));
  assert.deepEqual(keyed.map(([label, value]) => `${label}: ${value}`), ["At 0 s: 1 across", "At 0.5 s: 2 to 4 across, by chance"]);
  assert.ok(PREVIEW_FACTS.verified.some((f) => f.what.includes("0.3 across") && f.by.includes("0x748344")));
});

test("every value of an emitter is said in words: flags, the game's choices, numbers the game does not know", () => {
  const e = emitter();
  assert.equal(lineOf(e, "Spawn behaviour and lifetime", "Emits")![1].startsWith("Pictures a second"), true);
  assert.equal(lineOf(e, "Spawn behaviour and lifetime", "Rate, to")![1], "20 a second");
  // A flag the file holds as 3 is on, and says what the file holds.
  assert.equal(lineOf(e, "Spawn behaviour and lifetime", "Goes on after it (loop)")![1], "yes (the file holds 3)");
  assert.equal(lineOf(e, "Blend mode and picture", "Blend")![1], "SRCALPHA over ONE (adds light)");
  assert.match(lineOf(e, "Blend mode and picture", "Blend")![2]!, /Source 4 SRCALPHA, destination 1 ONE/);
  assert.equal(lineOf(e, "Blend mode and picture", "Stands")![1], "9: not one the game knows");
  assert.equal(lineOf(e, "Place, speed and direction", "Place")![1], "1, 2, 3");
  assert.equal(lineOf(e, "Place, speed and direction", "New speed at every step")![1], "no, yes, no");
  assert.equal(lineOf(e, "Place, speed and direction", "Moves")![1], "Round, in y and x");
  assert.equal(lineOf(e, "Gravity and pull", "Gravity pulls")![1], "0, -9.8, 0");
  // The values without a proven use are shown as the file holds them, never left out.
  assert.equal(lineOf(e, "Kept as the file holds them", "Number 16 of the record")![1], "7.5");
  assert.equal(lineOf(e, "Kept as the file holds them", "EFT value 1"), undefined);
  assert.equal(lineOf(e, "Kept as the file holds them", "EF3 value 1", "EF3")![1], "1");
  assert.equal(lineOf(e, "Kept as the file holds them", "EF3 value 2", "EF3")![1], "0");
  const skipped = emitter({ blend: { source: 99, destination: 1, sourceName: null, destinationName: "ONE", drawnAs: null, additive: true } });
  assert.match(lineOf(skipped, "Blend mode and picture", "Blend")![1], /not drawn/);
  assert.match(lineOf(skipped, "Blend mode and picture", "Blend")![2]!, /Source 99 \(not in the game's table of 13\)/);
  assert.equal(valueOf(record({ frameInterval: null as unknown as number }), { field: "frameInterval", label: "", kind: "real", unit: "s" }), "not a number s");
  assert.equal(shown(0.1), "0.1");
});

test("colour keys are shown with their swatch; without keys the picture brightens over its life", () => {
  assert.match(colourLines(record())[0]![2]!, /brightens evenly/);
  const lines = colourLines(record({ colorKeys: [{ rgba: [1, 0.5, 0, 1], time: 0 }, { rgba: [1, 1, 1, 0], time: 2 }] }));
  assert.deepEqual(lines.map(([label, value]) => `${label}: ${value}`), ["At 0 s: 1, 0.5, 0, 1", "At 2 s: 1, 1, 1, 0"]);
  assert.equal(swatch([1, 0.5, 0, 1]), "rgba(255, 128, 0, 1)");
  assert.equal(swatch([2, -1, null, 0.25]), "rgba(255, 0, 0, 0.25)");
});

test("each texture lists the emitters that step through it, once each", () => {
  const use = textureUse([emitter(), emitter({ textureFrames: [2, 7] }), emitter({ textureFrames: [] })], 4);
  assert.deepEqual(use, [[0], [], [0, 1], []]);
});

test("the preview leaves out the emitters switched off, or all but the one played alone", () => {
  const off = switched(switched(new Set(), 1), 3);
  assert.deepEqual([...off], [1, 3]);
  assert.deepEqual([...switched(off, 1)], [3]);
  assert.equal(leftOut(5, off, null), off);
  assert.deepEqual([...leftOut(5, off, 3)], [0, 1, 2, 4]);
  assert.equal(leftOut(5, off, 9), off);
  // The stage draws only what is left: a sequence's entries of a hidden emitter are not played.
  const entries = [{ effectId: 0, time: 0 }, { effectId: 2, time: 1 }, { effectId: 0, time: 2 }];
  assert.equal(playedOf(entries), entries);
  assert.deepEqual(playedOf(entries, new Set([0])).map((e) => e.time), [1]);
  assert.deepEqual(playedOf(entries, leftOut(3, new Set(), 0)).map((e) => e.time), [0, 2]);
});

test("the count of playing emitters leaves out the ones no blend draws, and says so", () => {
  const drawn = { blend: { drawnAs: ["a", "b"] } }, not = { blend: { drawnAs: null } };
  assert.equal(playWords([drawn, drawn, drawn], new Set()), "All 3 play in the preview");
  assert.equal(playWords([drawn, drawn, drawn], new Set([1])), "2 of 3 play in the preview");
  assert.equal(playWords([drawn, not, drawn], new Set()), "2 of 3 play in the preview; 1 has a blend the game cannot make and is not drawn");
  assert.equal(playWords([not, not, drawn], new Set([2])), "0 of 3 play in the preview; 2 have a blend the game cannot make and are not drawn");
  assert.equal(playWords([], new Set()), "All 0 play in the preview");
});

test("what the game proves and what is the studio's own are kept apart, each with its reason", () => {
  for (const f of [...PREVIEW_FACTS.verified, ...PREVIEW_FACTS.approximate]) assert.ok(f.what && f.by, f.what);
  assert.ok(PREVIEW_FACTS.verified.every((f) => /0x[0-9A-Fa-f]{6}/.test(f.by)), "each proven fact names where in the game");
  assert.ok(PREVIEW_FACTS.approximate.some((f) => /plays again and again/.test(f.what)));
  assert.ok(PREVIEW_FACTS.approximate.some((f) => /Episodes 4, 5 and 8/.test(f.what)));
});
