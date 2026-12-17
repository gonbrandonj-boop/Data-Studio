// An old client's table and the linked old server's copy, paired. The keys and words are run;
// what the view does is run in legacyPairFlow.test.ts; the screens reach React and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { pageOf, pairKey, PAIRS, parsePairKey, placeWords } from "../../src/features/legacy/pairs.ts";
import { parseLegacyFileKey } from "../../src/features/legacy/text.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("only the pairs Step one found the same are offered", () => {
  assert.deepEqual(
    PAIRS.map((p) => [p.kind, p.client, p.server]),
    [
      ["NpcQuest", "Npc\\NpcQuest.SData", "NpcQuest.SData"],
      ["KillStatus", "Character\\KillStatus.SData", "KillStatus.SData"],
    ],
  );
  assert.ok(!PAIRS.some((p) => /SetItem|GuildHouse/.test(p.server)), "their .ini holds other values");
});

test("a pair's tab is a client's file tab of its own key", () => {
  const key = pairKey(7, "NpcQuest");
  assert.equal(key, "legacy:7:pair:NpcQuest");
  assert.deepEqual(parsePairKey(key), { archiveId: 7, kind: "NpcQuest" });
  assert.deepEqual(parsePairKey(pairKey(12, "KillStatus")), { archiveId: 12, kind: "KillStatus" });
  // Neither key is read as the other's.
  assert.equal(parseLegacyFileKey(key), null);
  assert.equal(parsePairKey("legacy:7:text:e3"), null);
  assert.equal(parsePairKey("legacy:7:pair:SetItem"), null);
});

test("a place reads as the backend's words, and a row's page is found", () => {
  assert.equal(placeWords(["quests", 12, "results", 0, "experience"]), "quests 12 › results 0 › experience");
  assert.equal(placeWords([]), "");
  assert.equal(pageOf(0, 100), 0);
  assert.equal(pageOf(250, 100), 200);
});

test("the view loads on first use, from the client's tab, and from the Server page", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const PairView = lazy\(\(\) => import\("\.\/PairView"\)\);/);
  for (const file of ["src/features/legacy/LegacyFile.tsx", "src/features/legacy/LegacyHome.tsx", "src/features/legacy/openFile.ts", "src/App.tsx"])
    assert.doesNotMatch(read(file), /from "\.\/PairView"/, `${file} keeps it out of its chunk`);
  const file = read("src/features/legacy/LegacyFile.tsx");
  assert.match(file, /const pair = parsePairKey\(tabKey\);\s*if \(pair\) return <PairView tabKey=\{tabKey\} archiveId=\{pair\.archiveId\} kind=\{pair\.kind\} \/>;/);
  assert.match(read("src/features/legacy/openFile.ts"), /withFileTab\(s\.tabs, \{ key: pairKey\(archiveId, kind\), kind: "legacyfile", title, archiveId \}\)/);
  assert.match(read("src/features/legacy/LegacyHome.tsx"), /PAIRS\.map\(\(p\) => \(\s*<Button key=\{p\.kind\} icon=\{Columns2\} onClick=\{\(\) => openPair\(archiveId, p\.kind\)\}/);
});

test("the view acts only through its flow (legacyPairFlow.test.ts runs it), and the client's Undo asks about a paired change", () => {
  const view = read("src/features/legacy/PairView.tsx");
  assert.match(view, /void flow\.save\(\{\s*title: "Save both files\?"/);
  assert.doesNotMatch(view, /pairsApi\.(save|set|use|renew)\(/, "every edit and the save go through pairFlow");
  assert.match(view, /if \(useApp\.getState\(\)\.tabs\.some\(\(t\) => t\.key === tabKey\)\) void flow\.commit\(\);/, "a value being typed when the view closes is kept");
  assert.match(view, /setDraft\(tabKey, d, pendingWords\(d\.edits, d\.typing\)\)/, "the close names how many");
  assert.match(read("src/features/legacy/ClientChanges.tsx"), /const paired = pairedUndoAsk\(r, run\);\s*if \(paired\) return askConfirm\(paired\);/);
});

test("a map of the linked server folder stands on its client's ground, and says so while that client is not open", () => {
  const tab = read("src/features/servermap/MapTab.tsx");
  assert.match(tab, /groundClient\(tableId\)\.then\(/);
  assert.match(tab, /const drawn = client \|\| !!linked\?\.linked, archiveId = client \? own : \(linked\?\.client \?\? null\);/);
  assert.match(tab, /<MapPage tableId=\{tableId\} archiveId=\{archiveId\}/);
  assert.match(read("src/features/servermap/groundClient.ts"), /invoke<\{ linked: boolean; client: number \| null \}>\("legacy_map_client", \{ tableId \}\)/);
  assert.match(read("src/features/servermap/legacyGround.ts"), /if \(archiveId === null\) note = `The client linked to this server's Data folder is not open/);
});
