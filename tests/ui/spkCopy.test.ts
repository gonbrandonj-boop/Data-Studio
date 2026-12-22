import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { blocked, fileWords, largeOf, largeWords, summary, type SpkReview } from "../../src/lib/legacy/spkCopy.ts";

const review = (more: Partial<SpkReview> = {}): SpkReview => ({
  folder: "C:\\x\\Data", changed: 2, changedBytes: 100, changedLarge: 0, changedShown: [], added: 0, addedBytes: 0, addedLarge: 0, addedShown: [],
  same: 51968, absent: 0, leftOut: 0, pieceSize: 262144, ...more,
});

test("a comparison is said in a sentence, with what stays and what is never taken", () => {
  assert.equal(summary(review()), "2 files of the folder differ from the data.spk, 51,968 are the same.");
  assert.equal(
    summary(review({ changed: 1, same: 1, added: 1, absent: 3, leftOut: 1 })),
    "1 file of the folder differs from the data.spk, 1 is the same, 1 is not in it. 3 files of the data.spk are not in the folder and stay as they are. 1 file of the folder is never taken (keys, temporary files, names the game cannot ask for).",
  );
  assert.ok(summary(review({ changed: 0, same: 0, added: 7 })).startsWith("None of this folder's 7 files is a file of this data.spk. Choose the folder that holds its files"));
  assert.equal(summary(review({ changed: 0, same: 0, added: 0 })), "This folder holds no file the studio can take.");
});

test("a save starts only with something to save, a place for it, and a yes to large files kept in one piece", () => {
  assert.equal(blocked(null, "C:\\out\\data.spk", false, false), "Compare a folder first");
  assert.equal(blocked(review(), null, false, false), "Choose where the copy is saved");
  assert.equal(blocked(review(), "C:\\out\\data.spk", false, false), null);
  assert.equal(blocked(review({ changed: 0 }), "C:\\out\\data.spk", false, false), "No file of the folder differs from the data.spk");
  const onlyNew = review({ changed: 0, added: 3 });
  assert.ok(blocked(onlyNew, "C:\\out\\data.spk", false, false)?.includes("Tick the box"));
  assert.equal(blocked(onlyNew, "C:\\out\\data.spk", true, false), null);
  const large = review({ changedLarge: 1, addedLarge: 2, added: 2 });
  assert.equal(largeOf(large, false), 1);
  assert.equal(largeOf(large, true), 3);
  assert.ok(blocked(large, "C:\\out\\data.spk", false, false)?.startsWith("Agree to keep the large files in one piece"));
  assert.equal(blocked(large, "C:\\out\\data.spk", false, true), null);
  assert.ok(largeWords(1, 262144).startsWith("1 file is larger than 256"));
  assert.ok(largeWords(3, 262144).includes("how the game unlocks one is not known"));
});

test("a file of the list says its size and what it was", () => {
  assert.equal(fileWords({ name: "a", bytes: 2048, was: null }), "2.00 KiB, new");
  assert.equal(fileWords({ name: "a", bytes: 2048, was: 2048 }), "2.00 KiB, same size");
  assert.equal(fileWords({ name: "a", bytes: 2048, was: 1024 }), "2.00 KiB, was 1.00 KiB");
});

test("the dialog never names the data.spk as the place of its copy, and says a copy is untried", () => {
  const page = readFileSync(new URL("../../src/features/legacy/SpkCopy.tsx", import.meta.url), "utf8");
  assert.ok(page.includes('invoke<SpkReview | null>("legacy_spk_compare"'));
  assert.ok(page.includes('invoke<number>("legacy_spk_save_copy"'));
  assert.ok(page.includes("UNTRIED"), "the dialog says a saved copy has not run in the game");
  assert.ok(page.includes("samePath(picked, archive.path)"), "the data.spk's own path is refused before the save is asked");
  const tree = readFileSync(new URL("../../src/features/legacy/ClientTree.tsx", import.meta.url), "utf8");
  assert.ok(tree.includes("Save a changed copy"), "a data.spk's view offers it");
  assert.ok(tree.includes("{spk && <Button"), "and only a data.spk's");
  const tables = readFileSync(new URL("../../src/features/legacy/ClientTables.tsx", import.meta.url), "utf8");
  assert.ok(tables.includes("{spk && (") && tables.includes("Save a changed copy…"), "its tables page, where it opens, offers it too");
});
