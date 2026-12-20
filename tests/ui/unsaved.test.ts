// A map's edits that were not saved when the studio stopped: what is kept, how it reads back, and the offer's words.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { clientWords, draftOf, dropQuestion, editsOf, serverWords, waitFor, whyNotBack } from "../../src/features/servermap/unsaved/unsaved.ts";

const move = { op: "set", list: "buildings", row: 3, column: "x", value: "12" } as const;

test("what was kept reads back as the tab's edits, and what is no record of edits is not brought back", () => {
  const kept = { base: "aa", name: "world\\18.wld", seen: "bb", ops: [move, move], list: "buildings", joined: [1, 7, "x"], undone: [[move]], refused: [{ op: move, why: "the row changed" }, { why: "no op" }] };
  const d = draftOf(JSON.parse(JSON.stringify(kept)));
  assert.deepEqual(d, { base: "aa", seen: "bb", ops: [move, move], list: "buildings", name: "world\\18.wld", refused: [{ op: move, why: "the row changed" }], joined: [1] });
  assert.equal(editsOf(d ?? undefined), 3);
  // Edits only listed, not applied, are kept too: they were typed.
  assert.equal(editsOf(draftOf({ ops: [], refused: [{ op: move, why: "w" }] }) ?? undefined), 1);
  for (const bad of [null, 7, "x", {}, { ops: "no" }, { ops: [{ list: "no op" }] }, { ops: [] }]) assert.equal(draftOf(bad), null, JSON.stringify(bad));
  assert.equal(editsOf(undefined), 0);
});

test("the offer says how many edits, when, and when the file is another one", () => {
  const left = { at: Date.UTC(2026, 11, 19, 12), base: "aa", count: 3, draft: {} };
  const same = clientWords(left, "aa");
  assert.match(same, /^The client's map had 3 edits that were not saved when the studio stopped \(kept /);
  assert.doesNotMatch(same, /not the file/);
  assert.match(clientWords(left, "bb"), /not the file they were made on any more.*Edit view/);
  assert.doesNotMatch(clientWords(left, null), /not the file/, "not read yet: nothing is claimed");
  assert.match(clientWords({ ...left, count: 1 }, "aa"), /had 1 edit that was not saved/);
});

test("the server half's offer names what comes back", () => {
  const change = (row: number) => ({ list: "portals", row, words: `Portals row ${row}: taken out` });
  const left = { at: 1, changes: [change(0), change(1), change(2), change(3)], more: 6 };
  const words = serverWords(left);
  assert.match(words, /changes 10 rows: Portals row 0: taken out; Portals row 1: taken out; Portals row 2: taken out; and 7 more\.$/);
  assert.match(serverWords({ at: 1, changes: [], more: 0 }), /cannot be listed/);
  assert.match(serverWords({ at: 1, changes: [{ list: "size", row: null, words: "The size: 8 to 16" }], more: 0 }), /changes 1 row: The size: 8 to 16\.$/);
});

test("a tab's own edits are never replaced, a drop is asked, and big records are written less often", () => {
  assert.equal(whyNotBack(undefined), null);
  assert.equal(whyNotBack({ base: null, seen: null, ops: [], list: null }), null);
  assert.match(whyNotBack({ base: "a", seen: null, ops: [move], list: null }) ?? "", /Nothing was brought back/);
  assert.match(dropQuestion("client").text, /cannot be brought back/);
  assert.notEqual(dropQuestion("client").title, dropQuestion("server").title);
  assert.deepEqual([waitFor(0), waitFor(10), waitFor(400), waitFor(60_000)], [1_500, 1_500, 8_000, 30_000]);
});

test("nothing is written for a half before its offer is answered, and a closing tab forgets before its table closes", () => {
  const hook = readFileSync("src/features/servermap/unsaved/useUnsaved.ts", "utf8");
  // Live at once only with nothing kept and no problem; otherwise only by `answered`.
  assert.match(hook, /if \(!client && !shown\.client && !shown\.clientProblem\) keepLive\(now, "client"\)/);
  assert.match(hook, /if \(!server && !shown\.server && !shown\.serverProblem\) keepLive\(now, "server"\)/);
  assert.equal(hook.match(/keepLive\(/g)?.length, 3);
  const keeping = readFileSync("src/features/servermap/unsaved/keeping.ts", "utf8");
  assert.match(keeping, /isLive\(tableId, "client"\) && draft !== s\.draft/);
  assert.match(keeping, /isLive\(tableId, "server"\) &&/);
  const store = readFileSync("src/stores/app.ts", "utf8");
  assert.match(store, /forgotten\.then\(\(\) => api\.tableClose\(t\.tableId\)\)/);
  assert.match(store, /forgotten\.then\(\(\) => api\.archiveClose\(closing\)\)/);
});

test("what the history holds is said, and a trim is asked and never leaves fewer than five saves", async () => {
  const { keptWords, trimQuestion, trimWhy, LEAST_KEPT } = await import("../../src/features/servermap/worldWords.ts");
  const kept = { records: 28, snapshots: 1, copies: 31, bytes: 5 * 1024 * 1024, mostRecords: 300, mostSnapshots: 100 };
  assert.equal(keptWords(kept), "Kept for this map: 28 saves and 1 snapshot, in 31 copies of 5.00 MiB on the disk. Past 300 saves the oldest go by themselves; a snapshot stays until it is made no snapshot.");
  assert.equal(trimWhy(10, kept), null);
  assert.match(trimWhy(10, null) ?? "", /not read yet/);
  assert.match(trimWhy(LEAST_KEPT - 1, kept) ?? "", /at least its last 5 saves/);
  assert.match(trimWhy(NaN, kept) ?? "", /at least/);
  assert.match(trimWhy(28, kept) ?? "", /28 saves kept: none is older than the last 28/);
  const q = trimQuestion(10, kept);
  assert.match(q.title, /last 10 saves/);
  assert.match(q.text, /^The 18 older saves .* cannot be compared or brought back afterwards\. Every snapshot stays/);
  // The store's own floor is the same one (studio-world store.rs).
  assert.match(readFileSync("crates/studio-world/src/store.rs", "utf8"), new RegExp(`pub const LEAST_KEPT: usize = ${LEAST_KEPT};`));
});
