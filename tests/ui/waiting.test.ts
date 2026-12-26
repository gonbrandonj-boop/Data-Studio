// What is saved and still not in a client (src/features/saveAll/waiting.ts): a change kept in a client's change list
// is written into the client only by Save on its Files page, so the bottom bar, the Changes panel and Home say that
// it waits. Before this a saved table read as done everywhere while the client's files were as they had been.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { waitingCount, waitingLists } from "../../src/features/saveAll/waiting.ts";
import { indicators } from "../../src/components/statusRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const tabs = [
  { key: "dashboard", kind: "dashboard", title: "Home" },
  { key: "archive:1", kind: "archive", title: "Aurora · data.sah", archiveId: 1 },
  { key: "table:4", kind: "table", title: "Aurora · Item.SData", archiveId: 1 },
  { key: "archive:2", kind: "archive", title: "Borea · data.sah", archiveId: 2 },
];

test("the open clients whose change list holds something, in the order of their tabs", () => {
  const lists = { 1: { rows: [{}, {}], bytes: 3_153_136 }, 2: { rows: [], bytes: 0 }, 3: { rows: [{}], bytes: 10 } };
  assert.deepEqual(waitingLists({ tabs }, lists), [{ id: 1, key: "archive:1", title: "Aurora · data.sah", rows: 2, bytes: 3_153_136 }]);
  assert.equal(waitingCount({ tabs }, lists), 2);
  // A table of the client is not the client: its list is counted once. A client without a tab is not open.
  assert.equal(waitingCount({ tabs }, { ...lists, 2: { rows: [{}], bytes: 5 } }), 3);
  assert.deepEqual(waitingLists({ tabs }, {}), []);
  assert.equal(waitingCount({ tabs: [] }, lists), 0);
});

test("the bottom bar says what waits, beside what is not saved, and stays in a narrow window", () => {
  const facts = { client: null, setup: undefined, live: undefined, unsaved: 0 };
  assert.deepEqual(indicators(facts), []);
  assert.deepEqual(indicators({ ...facts, waiting: 0 }), []);
  const [one] = indicators({ ...facts, waiting: 1 });
  assert.deepEqual([one!.id, one!.text, one!.tone, one!.keep, one!.go], ["waiting", "1 waiting", "warn", true, "waiting"]);
  assert.match(one!.title, /^1 change waits in a client's change list: saved there, not yet written into the client's own files\./);
  const both = indicators({ ...facts, unsaved: 2, waiting: 3 });
  assert.deepEqual(both.map((i) => i.text), ["2 unsaved", "3 waiting"]);
  assert.match(both[1]!.title, /^3 changes wait /);
});

test("the frame, the Changes panel and Home read the same list, and a press goes to the client's Files page", () => {
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /const waiting = waitingCount\(\{ tabs \}, useChanges\(\)\);/);
  assert.match(shell, /indicators\(\{ client, setup, live, unsaved, waiting, table, recovery \}\)/);
  assert.match(shell, /if \(go === "waiting"\) \{[^}]*const first = waitingLists\(s, useChanges\.getState\(\)\)\[0\];\s+return void \(first && goClientPage\(first\.id, null\)\);/);
  const panel = read("src/features/drawer/ChangesPanel.tsx");
  assert.match(panel, /const waiting = waitingLists\(\{ tabs \}, useChanges\(\)\);/);
  assert.match(panel, /Saved, not in the client yet/);
  assert.match(panel, /onClick=\{\(\) => goClientPage\(w\.id, null\)\}/);
  assert.match(panel, /Save all does not write it\./);
  const home = read("src/features/Welcome.tsx");
  assert.match(home, /const staged = waitingLists\(\{ tabs \}, changes\);/);
  assert.match(home, /const waiting = unsaved\.length \+ staged\.reduce\(\(n, c\) => n \+ c\.rows, 0\);/);
});
