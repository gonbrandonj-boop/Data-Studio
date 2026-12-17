// What the effect editor does to the values, and that only what was changed is sent to be saved.
import { test } from "node:test";
import assert from "node:assert/strict";
import { addedKey, alsoIn, begin, changed, changedAll, clash, drawnAs, editsOf, hexOf, hueTurned, isDirty, movedKey, reachOf, redone, removedKey, rgbOf, rowsOf, sequencesOf, setKey, stillOn, summaryOf, textOf, undone, withRecord, withRows, type EditRecord, type Values } from "../../src/features/effectEdit/edits.ts";
import { flagged, typedIn } from "../../src/features/effectEdit/fields.ts";

const record = (over: Partial<EditRecord> = {}): EditRecord => ({
  ...{ name: [115, 0], destinationBlend: 1, sourceBlend: 4, meshIndex: -1, unknown44: 0, ef3RenderFields: [0, 0] },
  ...{ randomizeVelocity: [0, 0, 0], continueEmission: 1, motionMode: 0, animationLoop: 0, meshAnimation: 0, frameInterval: 0.5 },
  ...{ minimumRate: 10, maximumRate: 10, minimumLifetime: 1, maximumLifetime: 2, emissionDuration: 1, angularSpeed: 0 },
  ...{ spawnHalfExtents: [0, 0, 0], acceleration: [0, 0, 0], position: [0, 0, 0], minimumVelocity: [0, 0, 0], maximumVelocity: [0, 0, 0] },
  ...{ baseAxis: 0, accelerationEnabled: 0, attractionEnabled: 0, attractionTarget: [0, 0, 0], attractionStrength: 0 },
  ...{ randomSpin: 0, spinEnabled: 0, spinSpeed: 0, rotationAxis: 0, alternateUv: 0 },
  ...{ initialAngleAxis: 0, minimumAngleDegrees: 0, maximumAngleDegrees: 0, textureIds: [0] },
  ...{ colorKeys: [{ rgba: [1, 0, 0, 0.5], time: 0 }, { rgba: [0, 0, 1, 1], time: 1 }], velocityKeys: [], sizeKeys: [{ minimum: 1, maximum: 2, time: 0 }] },
  ...over,
});
const values = (over: Partial<Values> = {}): Values => ({
  ...{ base: "ab", signature: "EF3", meshes: ["a.3DE"], textures: ["fog.dds"] },
  records: [record(), record(), record()],
  sequences: [
    { name: [99, 97, 115, 116, 0], entries: [{ effectId: 0, time: 0 }, { effectId: 1, time: 0.5 }, { effectId: 9, time: 1 }] },
    { name: [], entries: [{ effectId: 1, time: 2 }] },
  ],
  ...over,
});

test("steps go back and forth, and typing on in one field is one step", () => {
  const file = values();
  const rate = (n: number) => withRecord(file, 0, { maximumRate: n });
  let d = changed(begin(file), rate(1), "0.maximumRate", 1000);
  d = changed(d, rate(12), "0.maximumRate", 1400);
  assert.equal(d.past.length, 1);
  d = changed(d, rate(13), "0.maximumRate", 5000); // later: a step of its own
  d = changed(d, withRecord(d.now, 0, { maximumLifetime: 3 }), "0.maximumLifetime", 5100);
  assert.equal(d.past.length, 3);
  const back = undone(undone(d));
  assert.equal(back.now.records[0]!.maximumRate, 12);
  assert.equal(redone(back).now.records[0]!.maximumRate, 13);
  // A change after a step back drops what came after it, and is no part of the step before.
  const other = changed(back, rate(50), "0.maximumRate", 5200);
  assert.deepEqual([other.future.length, undone(other).now.records[0]!.maximumRate], [0, 12]);
  const start = undone(undone(undone(undone(d))));
  assert.equal(start.now, file);
  assert.ok(!isDirty(start) && isDirty(d));
  // Typed back by hand: nothing is left to save.
  assert.ok(!isDirty(changed(begin(file), withRecord(file, 0, { maximumRate: 10 }))));
});

test("keys stay in the order of their times", () => {
  const rows = [[1, 0], [3, 1], [9, 4]];
  assert.deepEqual(addedKey(rows, 0, [0, 0]), [[1, 0], [2, 0.5], [3, 1], [9, 4]]);
  assert.deepEqual(addedKey(rows, 0, [0, 0], true)[1], [1, 0.5]);
  assert.deepEqual(addedKey(rows, 2, [0, 0]).at(-1), [9, 4.1]);
  assert.deepEqual(addedKey([], -1, [7, 0]), [[7, 0]]);
  assert.deepEqual(removedKey(rows, 1), [[1, 0], [9, 4]]);
  // Moved, a key takes the time of the place it goes to.
  assert.deepEqual(movedKey(rows, 1, -1), [[3, 0], [1, 1], [9, 4]]);
  assert.equal(movedKey(rows, 0, -1), rows);
  // Another time puts it where it belongs.
  assert.deepEqual(setKey(rows, 0, 1, 2), [[3, 1], [1, 2], [9, 4]]);
  assert.deepEqual(setKey(rows, 0, 0, 5), [[5, 0], [3, 1], [9, 4]]);
  assert.ok(!clash(rows) && clash(setKey(rows, 0, 1, 1)));
  // Every list as rows and back.
  const v = values();
  for (const list of ["colorKeys", "sizeKeys", "velocityKeys"] as const) assert.deepEqual(withRows(v, 0, list, rowsOf(v.records[0]!, list)), v);
});

test("a hue turns the colour alone", () => {
  assert.deepEqual(hueTurned([1, 0, 0], 120), [0, 1, 0]);
  assert.deepEqual(hueTurned([1, 0, 0], -120), [0, 0, 1]);
  assert.deepEqual(hueTurned([1, 0.5, 0], 180), [0, 0.5, 1]);
  // Above 1 it stays as strong; a grey has no hue.
  assert.deepEqual(hueTurned([4, 2, 2], 120), [2, 4, 2]);
  assert.deepEqual(hueTurned([0.3, 0.3, 0.3], 50), [0.3, 0.3, 0.3]);
  assert.equal(hexOf([1, 0.5, 7]), "#ff80ff");
  assert.deepEqual(rgbOf("#ff0033"), [1, 0, 0.2]);
});

test("a change of many emitters reaches those of its scope, and the starts of a sequence", () => {
  const v = values();
  assert.deepEqual([reachOf(v, "emitter", 2, 0), reachOf(v, "sequence", 2, 0), reachOf(v, "all", 2, 0)], [[2], [0, 1], [0, 1, 2]]);
  assert.deepEqual(alsoIn(v, [0, 1], 0), [1]);
  assert.deepEqual(alsoIn(v, [0], 0), []);
  const slower = changedAll(v, "time", 2, "sequence", 2, 0);
  const [a, b, c] = slower.records as [EditRecord, EditRecord, EditRecord];
  assert.deepEqual([a.colorKeys[1]!.time, a.minimumLifetime, a.maximumLifetime, a.emissionDuration, a.frameInterval], [2, 2, 4, 2, 1]);
  assert.deepEqual([b.maximumLifetime, c.maximumLifetime, c], [4, 2, v.records[2]]);
  assert.deepEqual(slower.sequences.map((s) => s.entries.map((e) => e.time)), [[0, 1, 2], [2]]);
  assert.deepEqual(changedAll(v, "time", 2, "emitter", 0, 0).sequences, v.sequences);
  assert.deepEqual(changedAll(v, "size", 3, "emitter", 1, 0).records[1]!.sizeKeys, [{ minimum: 3, maximum: 6, time: 0 }]);
  const pale = changedAll(v, "opacity", 0.5, "all", 0, 0).records[2]!;
  assert.deepEqual(pale.colorKeys.map((k) => k.rgba), [[1, 0, 0, 0.25], [0, 0, 1, 0.5]]);
  const green = changedAll(v, "hue", 120, "emitter", 0, 0).records[0]!;
  assert.deepEqual(green.colorKeys.map((k) => k.rgba), [[0, 1, 0, 0.5], [1, 0, 0, 1]]);
  // Nothing to do changes nothing, and what is no number stays none.
  assert.equal(changedAll(v, "hue", 360, "all", 0, 0), v);
  assert.equal(changedAll(v, "size", 1, "all", 0, 0), v);
  const odd = values({ records: [record({ maximumLifetime: null!, colorKeys: [{ rgba: [null!, 0, 1, 1], time: 0 }] })] });
  assert.equal(changedAll(odd, "time", 2, "all", 0, 0).records[0]!.maximumLifetime, null);
  assert.deepEqual(changedAll(odd, "hue", 90, "all", 0, 0).records, odd.records);
});

test("only what is other than in the file is sent", () => {
  const file = values();
  assert.deepEqual(editsOf(file, file), { records: [], starts: [], textures: [] });
  let now = withRecord(file, 1, { maximumRate: 5, position: [1, 0, 0], textureIds: [0, 1] });
  now = withRows(now, 1, "sizeKeys", [[1, 2, 0], [3, 4, 1]]);
  now = { ...now, textures: [...now.textures, "new.dds"], sequences: changedAll(file, "time", 2, "all", 0, 0).sequences };
  assert.deepEqual(editsOf(file, now), {
    records: [{ index: 1, values: { maximumRate: [5], position: [1, 0, 0] }, sizeKeys: [[1, 2, 0], [3, 4, 1]], textureIds: [0, 1] }],
    starts: [[0, 1, 1], [0, 2, 2], [1, 0, 4]],
    textures: ["new.dds"],
  });
});

test("an edited emitter is played as the studio's reader would say it", () => {
  const v = values();
  const drawn = summaryOf(record({ meshIndex: 0, textureIds: [0, 7], ef3RenderFields: [2, 0] }), v);
  assert.deepEqual([drawn.mesh, drawn.textureFrames, drawn.blend.drawnAs, drawn.depthWrite], [0, [0, null], ["SRCALPHA", "ONE"], true]);
  assert.equal(summaryOf(record(), v).mesh, null);
  assert.deepEqual([drawnAs(11, 99), drawnAs(12, 0), drawnAs(1, 12), drawnAs(13, 0), drawnAs(0, -1)], [["SRCALPHA", "INVSRCALPHA"], ["INVSRCALPHA", "SRCALPHA"], ["ONE", "INVSRCALPHA"], null, null]);
  assert.deepEqual([textOf([99, 97, 0, 5]), sequencesOf(v)[0]!.name.text], ["ca", "cast"]);
});

test("an answer that comes late goes to the same file's draft only", () => {
  const asked = begin(values());
  const later = changed(asked, withRecord(asked.now, 0, { maximumRate: 3 }));
  assert.equal(stillOn(later, asked), later);
  assert.equal(stillOn(undefined, asked), null);
  assert.equal(stillOn(null, asked), null);
  assert.equal(stillOn(begin(values({ base: "cd" })), asked), null);
});

test("a flag ticked again is what the file has", () => {
  assert.deepEqual([flagged(false, 5), flagged(true, 5), flagged(true, 2), flagged(true, 0), flagged(true, undefined)], [0, 5, 2, 1, 1]);
});

test("only a box that is typed in keeps Ctrl+Z for its text", () => {
  assert.ok(typedIn({ tagName: "INPUT", type: "text" }));
  for (const type of ["checkbox", "color"]) assert.ok(!typedIn({ tagName: "INPUT", type }));
  assert.ok(!typedIn({ tagName: "SELECT", type: "select-one" }) && !typedIn({ tagName: "BUTTON", type: "button" }));
});
