import { test } from "node:test";
import assert from "node:assert/strict";
import { askRuns, editSeen, findFolder, importText, keptOf, leftOutNote, namesTo, oneTarget, openOver, RENAME_NOTE, saveText, saveWhy, treeEdits } from "../../src/features/legacy/changes.ts";
import type { ClientChanges, ImportPlan } from "../../src/lib/legacy/editApi.ts";
import type { ClientRow, FolderNode } from "../../src/lib/legacy/openApi.ts";
import type { Item, Selection } from "../../src/features/legacy/tree.ts";

const node = (name: string, parent: number | null): FolderNode => ({ parent, name, nameBytes: null, folders: 0, files: 0, first: 0 });
const NODES = [node("Data", null), node("Effect", 0), node("DDS", 1), node("Item", 0)];

const PLAN: ImportPlan = {
  folder: "Data",
  files: [
    { from: "C:\\in\\Effect\\DDS\\b.dds", path: "Data\\Effect\\DDS\\b.dds", replaces: true },
    { from: "C:\\in\\Effect\\a.dds", path: "Data\\Effect\\a.dds", replaces: true },
    { from: "C:\\in\\Effect\\new.txt", path: "Data\\Effect\\new.txt", replaces: false },
  ],
  merges: ["Data\\Effect"],
  empty: [],
  leftOut: 0,
  leftOutNames: [],
  alike: [],
};

const VIEW: ClientChanges = {
  archiveId: 1,
  indexSha256: "ab".repeat(32),
  rows: [
    { id: 0, kind: "add", text: "Add Data\\new.txt (3 bytes, from C:\\in\\new.txt)", lost: null },
    { id: 1, kind: "deleteFile", text: "Delete Data\\readme.txt", lost: null },
  ],
  refused: null,
  leftovers: [],
  bytes: 2048,
};

test("an import keeps the client's file only where the user said so, the same for all at once", () => {
  assert.deepEqual(keptOf(PLAN, {}), [], "every file of the same name is replaced unless the user says not to");
  assert.deepEqual(keptOf(PLAN, { "C:\\in\\Effect\\a.dds": false }), ["C:\\in\\Effect\\a.dds"]);
  assert.deepEqual(keptOf(PLAN, { "C:\\in\\Effect\\new.txt": false }), [], "a new file replaces nothing, so nothing is kept");
});

test("the import's one question names its folder, what it replaces and the folders it merges", () => {
  const text = importText(PLAN, {});
  assert.match(text, /^3 files into Data/);
  assert.match(text, /2 replace files of the same name/);
  assert.match(text, /Data\\Effect is there already: its contents are merged/);
  assert.match(importText(PLAN, { "C:\\in\\Effect\\a.dds": false }), /^2 files into Data.*1 replaces a file of the same name; 1 is kept as the client has it/);
  assert.equal(importText({ ...PLAN, files: [PLAN.files[2]!], merges: [] }, {}), "1 file into Data.");
  assert.equal(importText({ ...PLAN, files: [], merges: [], empty: ["Data\\New"] }, {}), "1 empty folder into Data.", "an empty folder is made");
  assert.equal(leftOutNote(PLAN), null);
  assert.match(leftOutNote({ ...PLAN, leftOut: 2, leftOutNames: ["x?.txt", "link"] }) ?? "", /^2 files are left out.*x\?\.txt, link/);
});

test("Save runs only with changes none of which lost its file, and no file of the client open in a tab", () => {
  assert.equal(saveWhy(VIEW, 0), null);
  assert.match(saveWhy(undefined, 0) ?? "", /being read/);
  assert.match(saveWhy({ ...VIEW, rows: [] }, 0) ?? "", /no changes/);
  const lost = { ...VIEW, rows: [{ ...VIEW.rows[0]!, lost: "Data\\x is not in data.sah any more" }] };
  assert.match(saveWhy(lost, 0) ?? "", /^1 change no longer finds its file.*undo it first/);
  assert.match(saveWhy(VIEW, 2) ?? "", /Close this client's 2 files open in tabs/);
  const text = saveText(VIEW, "2026-12-11 14.05.33");
  assert.match(text, /^2 changes go into data\.sah and data\.saf/);
  assert.match(text, /data\.sah\.before-2026-12-11 14\.05\.33/);
  assert.match(text, /2\.00 KiB/, "formatBytes's words");
  // One change is said as one.
  const one = { ...VIEW, rows: VIEW.rows.slice(0, 1) };
  assert.match(saveText(one, "2026-12-11 14.05.33"), /^1 change goes into data\.sah and data\.saf/);
  assert.match(saveText(one, "", true), /^1 change goes into the folder/);
});

test("a rename warns that tables naming the file keep its old name", () => {
  assert.match(RENAME_NOTE, /Tables/);
  assert.match(RENAME_NOTE, /old name/);
});

test("after a save the open folder is found again by its names, else Data", () => {
  assert.deepEqual(namesTo(NODES, 2), ["Data", "Effect", "DDS"]);
  const after = [node("Data", null), node("Item", 0), node("effect", 0), node("DDS", 2)];
  assert.equal(findFolder(after, ["Data", "Effect", "DDS"]), 3, "found by its names, in any letter case");
  assert.equal(findFolder(after, ["Data", "Gone"]), 0);
  assert.equal(findFolder(after, ["Data"]), 0);
});

const row = (index: number, name: string): ClientRow => ({ index, name, nameBytes: null, size: 1, offset: 0, extension: "", formatId: "", category: "other", mark: null });
const ITEMS: Item[] = [{ kind: "d", node: 2 }, { kind: "f", row: row(7, "a.dds") }, { kind: "f", row: row(8, "b.dds") }];
const sel = (...keys: string[]): Selection => ({ keys: new Set(keys), anchor: 0 });

test("Rename and Replace work on the one item selected", () => {
  assert.deepEqual(oneTarget(NODES, ITEMS, sel("f7")), { file: 7, name: "a.dds" });
  assert.deepEqual(oneTarget(NODES, ITEMS, sel("d2")), { folder: 2, name: "DDS" });
  assert.equal(oneTarget(NODES, ITEMS, sel("f7", "f8")), null);
  assert.equal(oneTarget(NODES, ITEMS, sel()), null);
});

test("the tree's actions carry the index their tree was read from, and none runs while it is read again", () => {
  const sha = "cd".repeat(32);
  assert.equal(editSeen(sha, sha), sha, "the tree was read from the client's index: its actions carry that hash");
  assert.equal(editSeen("ab".repeat(32), sha), null, "after a save the old tree's numbers name other files: no action runs");
  assert.equal(editSeen(null, sha), null, "a tree not read yet, or whose re-read failed, runs nothing");
});

test("a folder found again by its names takes the later of twins, as the studio's back end does", () => {
  const twins = [node("Data", null), node("Item", 0), node("ITEM", 0), node("Item", 0)];
  assert.equal(findFolder(twins, ["Data", "Item"]), 3, "the later of two of exactly that name");
  assert.equal(findFolder(twins, ["Data", "item"]), 3, "the later of those the game folds alike");
  assert.equal(findFolder([node("Data", null), node("ITEM", 0), node("item", 0)], ["Data", "Item"]), 2);
});

test("an ask from the root menu waits for the change list and the tree", () => {
  assert.equal(askRuns("save", undefined, "ab"), false, "Save waits until the list is read");
  assert.equal(askRuns("save", VIEW, "ab"), true);
  assert.equal(askRuns("importFiles", undefined, "ab"), true, "an import needs the tree, not the list");
  assert.equal(askRuns("drop", VIEW, null), false, "nothing runs while the tree is read again");
});

test("no tree action runs until the open folder's listing for the client's index has returned", () => {
  const [old, sha] = ["ab".repeat(32), "cd".repeat(32)];
  assert.deepEqual(treeEdits(sha, { folder: 0, sha }, 0, sha, null), { seen: sha, why: null }, "tree and listing read from the client's index");
  const reread = treeEdits(sha, { folder: 0, sha: old }, 0, sha, null);
  assert.equal(reread.seen, null, "after a save the tree is read again, the folder's rows are still the old index's: no action runs");
  assert.match(reread.why ?? "", /being read/);
  assert.equal(treeEdits(sha, { folder: 2, sha }, 0, sha, null).seen, null, "the rows listed are another folder's");
  assert.equal(treeEdits(sha, null, 0, sha, null).seen, null, "no folder listed yet");
  const failed = treeEdits(sha, { folder: 0, sha: old }, 0, sha, "the index could not be read");
  assert.equal(failed.seen, null, "a listing that failed keeps every action off");
  assert.match(failed.why ?? "", /could not be read \(the index could not be read\)/, "and says why");
  assert.equal(treeEdits(old, { folder: 0, sha }, 0, sha, null).seen, null, "the tree read from another index runs nothing");
});

test("a Replace shows the tabs open on its file anew, and asks first where typing is not saved", () => {
  const tab = (key: string, archiveId: number, entry?: number) => ({ key, title: key, archiveId, ...(entry !== undefined && { asset: { type: "texture" as const, entry } }) });
  const tabs = [tab("fire", 1, 3), tab("en.txt", 1, 4), tab("other", 1, 5), tab("another client's", 2, 3), tab("the client", 1)];
  const out = openOver(tabs, 1, [3, 4], { "en.txt": "Not saved" });
  assert.deepEqual(out.reload.map((t) => t.key), ["fire"], "nothing typed: shown anew at once");
  assert.deepEqual(out.ask.map((t) => t.key), ["en.txt"], "typing not saved: asked first");
  assert.deepEqual(openOver(tabs, 1, [], {}), { reload: [], ask: [] }, "a change that gives no file new bytes touches no tab");
});
