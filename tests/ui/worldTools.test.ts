// A map tab's History, Versions, Problems and Notes (servermap/WorldTools.tsx, crates/studio-world, tested in Rust). The
// words are run; the screens reach React, three.js and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { changeLines, clientLayer, HALF_SAVED, halfLines, halvesOf, problemCount, takeBackWhy } from "../../src/features/servermap/worldWords.ts";
import { clientKey, isClientHalf } from "../../src/lib/drafts.ts";
import type { Entry, Problem } from "../../src/lib/legacy/worldApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const first: Entry = { id: 1, at: 0, server: { sha: "a", first: true, changes: [], more: 0 }, client: null };
const save: Entry = { id: 2, at: 1, server: null, client: { sha: "b", first: false, changes: [{ list: "npcs", row: 3, words: "NPCs row 3: x 1 to 2" }], more: 2 } };

test("a record names the halves it kept and what changed in each", () => {
  assert.deepEqual(halvesOf(first), ["server"]);
  assert.deepEqual(halvesOf(save), ["client"]);
  assert.match(halfLines(first.server!)[0]!, /first copy/);
  assert.deepEqual(halfLines(save.client!), ["NPCs row 3: x 1 to 2", "and 2 more changes"]);
  assert.deepEqual(changeLines([], 0), ["The same as now."]);
});

test("History says the client's map is kept when it goes in the change list", () => {
  assert.match(HALF_SAVED.client, /in the change list/);
  const history = read("src/features/servermap/HistoryDialog.tsx");
  assert.match(history, /HALF_SAVED\[h\]/);
  assert.match(history, /not when\s+the client's file is written/);
});

test("Take back and Bring back tell the command whether the tab holds client edits", () => {
  assert.match(read("src/features/servermap/HistoryDialog.tsx"), /worldApi\.takeBack\(map, e\.id, clientHeld\)/);
  assert.match(read("src/features/servermap/VersionsDialog.tsx"), /worldApi\.bringBack\(map, chosen, .+, clientHeld\)/);
});

test("the first copy of a map cannot be taken back; a later save can", () => {
  assert.notEqual(takeBackWhy(first), null);
  assert.equal(takeBackWhy(save), null);
});

test("a client problem goes to the page's layer; named boxes by their type", () => {
  const p = (list: string, row: number, half: Problem["half"] = "client"): Problem => ({ half, list, row, rule: "x", words: "", error: false });
  assert.equal(clientLayer(p("npcs", 0), []), "npcs");
  assert.equal(clientLayer(p("namedBoxes", 1), [2, 0]), "labels");
  assert.equal(clientLayer(p("namedBoxes", 0), [2, 0]), "boxes");
  assert.equal(clientLayer(p("namedBoxes", 5), [2, 0]), null, "a row that is not there");
  assert.equal(clientLayer(p("portals", 0, "server"), []), null, "a server row goes to the table");
  assert.equal(problemCount([]), "No problems found.");
  assert.equal(problemCount([{ ...p("npcs", 0), error: true }, p("npcs", 1), p("npcs", 2)]), "1 error and 2 warnings.");
});

test("the map tab keeps its history and shows the tools; the .wld page inside it has no button back to it", () => {
  assert.equal(isClientHalf(clientKey(4)), true);
  assert.equal(isClientHalf("legacy:4:12"), false);
  assert.match(read("src/features/servermap/MapTab.tsx"), /useWorldRecord\(/);
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /lazy\(\(\) => import\("\.\/WorldTools"\)\)/, "the tools load with the 3D page, not at startup");
  const tools = read("src/features/servermap/WorldTools.tsx");
  for (const d of ["HistoryDialog", "VersionsDialog", "ProblemsDialog", "NotesDialog"]) assert.match(tools, new RegExp(`lazy\\(\\(\\) => import\\("\\./${d}"\\)\\)`));
  assert.match(read("src/features/legacy/LegacyMap.tsx"), /!isClientHalf\(tabKey\)/);
});
