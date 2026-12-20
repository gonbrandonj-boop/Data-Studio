// Check client's words, and that its dialog loads in its own chunk as a job with Cancel.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { LISTED, checkProgressText, checkSums, folderLines, foldersText, moreText, sameNamesText } from "../../src/features/legacy/check.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const group = (n: number) => ({ title: "t", why: null, files: Array.from({ length: n }, (_, i) => ({ entry: i, path: `p${i}`, why: null })) });

test("progress counts the files checked", () => {
  assert.equal(checkProgressText(undefined), "Reading the client's index…");
  assert.equal(checkProgressText({ done: 0, total: 0 }), "Reading the client's index…");
  assert.equal(checkProgressText({ done: 1234, total: 48119 }), "Checking 1,234 of 48,119 files (2%)");
});

test("the sums count fine, flagged and not checked files apart", () => {
  const sameNames = { names: 4543, byMaps: 353, listed: group(900) };
  const check = { client: "EP6", files: 48119, fine: 47000, flagged: [group(2), group(3)], notChecked: [group(600)], sameNames };
  // The names in more than one folder are said apart: they are in neither sum.
  assert.equal(checkSums(check), "48,119 files: 47,000 fine, 5 flagged, 600 not checked");
  assert.equal(sameNamesText(check), "4,543 file names stand in more than one folder; 353 of them have a file in a folder a map's files are read from");
  assert.equal(sameNamesText({ sameNames: { names: 1, byMaps: 1, listed: group(2) } }), "1 file name stands in more than one folder; 1 of them has a file in a folder a map's files are read from");
  assert.equal(sameNamesText({ sameNames: { names: 0, byMaps: 0, listed: group(0) } }), null);
});

test("the client's folders are listed as it spells them, a missing one said, and shown before the check runs", () => {
  const index = {
    files: 1200,
    categories: [
      { category: "world" as const, folder: "World", files: 3, spellings: [{ path: "data\\WORLD", files: 3 }] },
      { category: "terrainDetail" as const, folder: "Terrain\\Detail", files: 7, spellings: [{ path: "Terrain\\Detail", files: 5 }, { path: "terrain\\DETAIL", files: 2 }] },
      { category: "sky" as const, folder: "Sky", files: 0, spellings: [] },
    ],
  };
  assert.deepEqual(folderLines(index), [
    { folder: "World", spelled: "data\\WORLD", files: 3, missing: false },
    { folder: "Terrain\\Detail", spelled: "Terrain\\Detail (5), terrain\\DETAIL (2)", files: 7, missing: false },
    { folder: "Sky", spelled: "not in this client", files: 0, missing: true },
  ]);
  assert.equal(foldersText(index), "1,200 files; 10 of them in the 3 folders the game reads a map's and a creature's files from");
  const dialog = read("src/features/legacy/ClientCheck.tsx");
  // Asked when the dialog opens, not when Check is pressed; a failure is said, never an empty list.
  assert.match(dialog, /assetsApi\.summary\(archiveId\)\.then\(\(s\) => live && setIndex\(s\), \(e\) => live && setIndex\(errorMessage\(e\)\)\)/);
  assert.match(dialog, /The client's folders could not be listed: \{index\}/);
  assert.match(dialog, /A file of the right name in another folder is not used in its place\./);
});

test("a long group lists its first files and counts the rest", () => {
  assert.equal(moreText(group(LISTED)), null);
  assert.equal(moreText(group(LISTED + 1234)), "and 1,234 more");
});

test("Check client loads lazily, runs as a job with Cancel, and says it writes nothing", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const ClientCheck = lazy\(\(\) => import\("\.\/ClientCheck"\)\);/);
  const dialog = read("src/features/legacy/ClientCheck.tsx");
  assert.match(dialog, /checkApi\.start\(archiveId\)/);
  assert.match(dialog, /api\.jobCancel\(jobId\)/);
  assert.match(dialog, /nothing is written to the client/);
  assert.match(dialog, /never as fine/);
  // A double click on Check starts one check, not two.
  assert.match(dialog, /if \(starting\.current\) return;\s+starting\.current = true;/);
  assert.match(dialog, /\} finally \{\s+starting\.current = false;\s+\}/);
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /action === "check"\) setChecking\("client"\)/);
  assert.doesNotMatch(home, /import ClientCheck|from "\.\/ClientCheck"/, "only through the lazy route");
  assert.match(read("src/lib/legacy/checkApi.ts"), /invoke<number>\("legacy_check_client", \{ id \}\)/);
});
