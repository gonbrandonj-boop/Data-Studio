// The one clip bar of every viewer: its times, and who uses it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { FRAME, SPEEDS, elapsedOf, frameAt, played, stepped } from "../../src/components/clipTime.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is ${b}`);

test("a step is one frame, 1/30 s, and lands on a frame", () => {
  near(stepped(0, 1, 1), 1 / 30);
  near(stepped(2 * FRAME, -1, 1), FRAME);
  near(stepped(2.4 * FRAME, 1, 1), 3 * FRAME);
  near(stepped(2.4 * FRAME, -1, 1), 2 * FRAME);
  near(stepped(0, 1, 2, 0.1), 0.1);
});

test("the end wraps, also after every step of a clip and back from its start", () => {
  let at = 0;
  for (let i = 0; i < 29; i++) at = stepped(at, 1, 1);
  near(at, 29 * FRAME);
  assert.equal(stepped(at, 1, 1), 0);
  near(stepped(0, -1, 1), 29 * FRAME);
  assert.equal(stepped(1, 1, 1), 0, "from the very end, the slider's last place, the first frame comes next");
  assert.equal(stepped(0, 1, 0), 0, "a clip of one frame stays");
  near(played(0.9, 0.2, 1, 1), 0.1);
  assert.equal(played(0.5, 1, 1, 0), 0);
});

test("a window that slept goes on where it was: one frame is a quarter of a second at most", () => {
  near(elapsedOf(1000, 1016), 0.016);
  near(elapsedOf(1000, 3_600_000), 0.25);
  assert.equal(elapsedOf(1000, 990), 0);
  assert.match(read("src/components/ClipBar.tsx"), /const elapsed = elapsedOf\(last, time\);/);
  // A long way to a time is left as soon as another one is asked for.
  assert.match(read("src/components/ClipBar.tsx"), /await show\.current\(to, \(\) => live\);/);
  assert.match(read("src/features/effectStage.ts"), /while \(play && this\.play === play && live\(\)\)/);
});

test("the speed goes from a quarter to twice", () => {
  assert.deepEqual([SPEEDS[0], SPEEDS.at(-1)], [0.25, 2]);
  assert.ok(SPEEDS.includes(1));
  near(played(0, 1, 0.25, 10), 0.25);
  near(played(0, 1, 2, 10), 2);
});

test("a stepped model shows each of its frames once", () => {
  let at = 0;
  const seen = [];
  for (let i = 0; i < 4; i++) (seen.push(frameAt(at, 4, 0.07)), (at = stepped(at, 1, 4 * 0.07, 0.07)));
  assert.deepEqual(seen, [0, 1, 2, 3]);
  assert.equal(at, 0);
  assert.equal(frameAt(4 * 0.07, 4, 0.07), 3);
});

test("every viewer that plays something uses the one bar, and none has a player of its own", () => {
  for (const path of ["src/features/ModelViewer.tsx", "src/features/legacy/RowModel.tsx", "src/features/legacy/LegacyModel.tsx"]) {
    assert.match(read(path), /<ClipBar\s/, path);
    assert.doesNotMatch(read(path), /\bPause\b|setPlaying/, path);
  }
  const bar = read("src/components/ClipBar.tsx");
  // A frame waits for the one before it, so an older clip's never lands after a newer one's; a refusal stops the playing.
  assert.match(bar, /queue\.current = queue\.current\.then\(async \(\) => \{\s+if \(!live\) return;/);
  assert.match(bar, /if \(live\) \(setError\(errorMessage\(e\)\), setPlaying\(false\)\)/);
});

test("an old client's vertex-frame model draws by the frame on screen, not by a state that can be a draw behind", () => {
  // Dragged to 5 and back to 3 before React drew 5: compared with the state, 3 was skipped and 5 stayed under "Frame 3".
  const page = readFileSync("src/features/legacy/LegacyModel.tsx", "utf8");
  assert.match(page, /if \(f !== drawn\.current\) \{\s+await modelsApi\.frame\(id, f\);\s+setBuffers\(await api\.modelFrame\(id, null\)\);\s+drawn\.current = f;/);
});
