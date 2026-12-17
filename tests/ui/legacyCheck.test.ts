// Check client's words, and that its dialog loads in its own chunk as a job with Cancel.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { LISTED, checkProgressText, checkSums, moreText } from "../../src/features/legacy/check.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const group = (n: number) => ({ title: "t", why: null, files: Array.from({ length: n }, (_, i) => ({ entry: i, path: `p${i}`, why: null })) });

test("progress counts the files checked", () => {
  assert.equal(checkProgressText(undefined), "Reading the client's index…");
  assert.equal(checkProgressText({ done: 0, total: 0 }), "Reading the client's index…");
  assert.equal(checkProgressText({ done: 1234, total: 48119 }), "Checking 1,234 of 48,119 files (2%)");
});

test("the sums count fine, flagged and not checked files apart", () => {
  const check = { client: "EP6", files: 48119, fine: 47000, flagged: [group(2), group(3)], notChecked: [group(600)] };
  assert.equal(checkSums(check), "48,119 files: 47,000 fine, 5 flagged, 600 not checked");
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
