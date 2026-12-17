import { test } from "node:test";
import assert from "node:assert/strict";
import { buildProgressText, endWords, EPISODES, startWhy } from "../../src/features/legacy/build.ts";

test("Start says what is missing: the folder to build from, the episode, then the folder for the new client", () => {
  assert.match(startWhy("folder", null, "D:\\New", 4) ?? "", /folder to build from/);
  assert.match(startWhy("folder", "D:\\Data", "D:\\New", null) ?? "", /episode/);
  assert.match(startWhy("new", null, "D:\\New", null) ?? "", /episode/);
  assert.match(startWhy("new", null, null, 8) ?? "", /folder for the new client/);
  assert.equal(startWhy("rebuild", null, "D:\\New", null), null, "a rebuild keeps the client's own episode");
  assert.equal(startWhy("folder", "D:\\Data", "D:\\New", 6), null);
  assert.deepEqual(EPISODES.map((e) => e.episode), [4, 5, 6, 8]);
});

test("progress counts each file written, then each read back", () => {
  assert.equal(buildProgressText(undefined), "Starting…");
  assert.equal(buildProgressText({ done: 0, total: 0 }), "Starting…");
  assert.equal(buildProgressText({ done: 1234, total: 2 * 24633 }), "Writing 1,234 of 24,633 files (5%)");
  assert.equal(buildProgressText({ done: 24633, total: 2 * 24633 }), "Writing 24,633 of 24,633 files (100%)");
  assert.equal(buildProgressText({ done: 24633 + 12317, total: 2 * 24633 }), "Reading back 12,317 of 24,633 files (50%)");
});

test("a build's end in words: done asks to open it; a cancel or a failure says nothing was kept", () => {
  assert.deepEqual(endWords({ ok: true, cancelled: false }), { tone: "ok", text: "Done. Open it?" });
  assert.deepEqual(endWords({ ok: true, cancelled: true }), { tone: "warn", text: "Cancelled: nothing was kept." });
  assert.deepEqual(endWords({ ok: false, cancelled: false }), { tone: "err", text: "Nothing was kept: the words above say why." });
});
