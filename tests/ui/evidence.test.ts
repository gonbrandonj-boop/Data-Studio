// What a client's tables say of its episode: the short answer in its Properties names an episode only when they do.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { episodesText, fitsShort, tableLeaf, type Evidence } from "../../src/lib/legacy/evidenceWords.ts";

const said = (fits: number[], tables = 3): Evidence => ({
  index: "", conclusion: "", silent: [], fits,
  tables: Array.from({ length: tables }, (_, i) => ({ path: `Data\\T${i}.SData`, form: "", episodes: fits, otherEnvelope: false })),
});

test("an episode is named only when every table fits one alone", () => {
  assert.deepEqual(fitsShort(said([5])), { text: "Episode 5", sure: true });
  assert.deepEqual(fitsShort(said([4, 5])), { text: "Episode 4 or 5: not told apart", sure: false });
  assert.deepEqual(fitsShort(said([4, 5, 6])), { text: "Episode 4, 5 or 6: not told apart", sure: false });
  assert.deepEqual(fitsShort(said([])), { text: "No one episode", sure: false }, "tables of several episodes");
  assert.deepEqual(fitsShort(said([], 0)), { text: "Nothing", sure: false }, "no table tells");
  assert.equal(episodesText([]), "");
  assert.equal(tableLeaf("Data\\Item\\Item.SData"), "Item.SData");
  assert.equal(tableLeaf("Item.SData"), "Item.SData");
});

test("the answer is asked of the app by a command it registers, and shown in the client's Properties", () => {
  const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
  assert.match(read("src-tauri/src/lib.rs"), /legacy::evidence::legacy_client_evidence,/);
  assert.match(read("src/features/legacy/ClientEvidence.tsx"), /invoke<Evidence>\("legacy_client_evidence", \{ id: archiveId \}\)/);
  assert.match(read("src/features/Inspector.tsx"), /<ClientEvidence key=\{archive\.id\} archiveId=\{archive\.id\} \/>/);
  // Another client's answer is never shown under the client in front.
  assert.match(read("src/features/legacy/ClientEvidence.tsx"), /read\?\.of === archiveId \? read : null/);
});
