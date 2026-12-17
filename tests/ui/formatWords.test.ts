// Save in another format says what happened (new files written, one change staged in the
// client's list, or nothing, and why), never what the button meant to do.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { formatOutcome } from "../../src/features/table/formatWords.ts";

const LABEL = "Episode 8, legacy file (Item.SData, 134 bytes, encrypted)";
const none = { written: [], added: false, staged: null };

test("new files written are named", () => {
  const said = formatOutcome({ ...none, written: [{ path: "D:\\out\\Item.SData" }] }, LABEL, null);
  assert.deepEqual(said, { tone: "ok", text: `Saved D:\\out\\Item.SData as ${LABEL}` });
});

test("a change staged into the client is one change in Changes", () => {
  const said = formatOutcome({ ...none, added: true, staged: { warnings: [] } }, LABEL, "Item.SData");
  assert.equal(said.tone, "ok");
  assert.match(said.text, /^Your client's Item\.SData becomes Episode 8, legacy file .*: one change in Changes\./);
});

test("after a change into the client the words say the edits are in it, and whether the tab holds that file", () => {
  const taken = formatOutcome({ ...none, added: true, taken: true, staged: { warnings: [] } }, LABEL, "01.ITM");
  assert.match(taken.text, /one change in Changes\. .* Your edits are in it, and this table now holds that file: Save puts your next edits into the client too\.$/);
  const kept = formatOutcome({ ...none, added: true, taken: false, staged: { warnings: [] } }, LABEL, "Npc.MON");
  assert.match(kept.text, /Your edits are in it\. This table stays open in its earlier form, and its Save is refused now: close it and open Npc\.MON again to go on editing\.$/);
  assert.doesNotMatch(kept.text + taken.text, /stays open, with its edits/);
});

test("nothing staged says so, with the reason, and never claims a change", () => {
  const why = "Item\\Item.SData holds these values already: nothing was added to the change list.";
  const same = formatOutcome({ ...none, staged: { warnings: [{ message: why }] } }, LABEL, "Item.SData");
  assert.equal(same.tone, "warn");
  assert.doesNotMatch(same.text, /one change in Changes/);
  assert.equal(same.text, `Nothing was staged: ${why}`);
  const gone = formatOutcome(none, LABEL, "Item.SData");
  assert.deepEqual(gone, { tone: "warn", text: "Nothing was staged: this table is no client's table any more." });
});

test("no file written says so", () => {
  assert.deepEqual(formatOutcome(none, LABEL, null), { tone: "warn", text: "Nothing was written." });
});

test("Episode 8's files of several into the client name them, and keep the table's own file and its edits", () => {
  const texts = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"].map((l) => `DBItemText_${l}.SData`);
  const seven = formatOutcome({ ...none, added: true, ownKept: true, staged: { warnings: [], files: ["DBItemData.SData", ...texts] } }, "Episode 8 (DBItemData)", "Item.SData");
  assert.equal(seven.tone, "ok");
  assert.match(seven.text, /^Your client's DBItemData\.SData and its six text files become Episode 8 \(DBItemData\): one change in Changes, which one Undo takes back whole\./);
  assert.match(seven.text, /Your edits are in it, and stay in this table unsaved: its own Item\.SData is not changed\.$/);
  const one = formatOutcome({ ...none, added: true, ownKept: true, staged: { warnings: [{ message: "A note." }], files: ["DBMonsterData.SData"] } }, "Episode 8 (DBMonsterData)", "Monster.SData");
  assert.match(one.text, /^Your client's DBMonsterData\.SData becomes Episode 8 \(DBMonsterData\): one change in Changes\. .* is not changed\. A note\.$/);
  // The backend says whether the table's own file was one of the set; the same file names say nothing.
  const files = ["NpcQuest.SData", "NpcQuestTrans_USA.SData"];
  const kept = formatOutcome({ ...none, added: true, ownKept: true, staged: { warnings: [], files } }, "Episode 8", "NpcQuest.SData");
  assert.match(kept.text, /^Your client's NpcQuest\.SData, NpcQuestTrans_USA\.SData become Episode 8: .* its own NpcQuest\.SData is not changed\.$/);
  assert.doesNotMatch(kept.text, /refused/);
  const over = formatOutcome({ ...none, added: true, ownKept: false, staged: { warnings: [], files } }, "Episode 8", "NpcQuest.SData");
  assert.match(over.text, /its Save is refused now: close it and open NpcQuest\.SData again/);
});

test("the dialog asks no folder for Episode 8's files into the client, and names what they replace", () => {
  const dialog = readFileSync(new URL("../../src/features/table/SaveCopyDialog.tsx", import.meta.url), "utf8");
  assert.match(dialog, /const asks = over && !\(into && setOver !== null\);/);
  assert.match(dialog, /replaces \{setOver \?\? episodes\.client\}; Undo in Changes/);
  assert.match(dialog, /overOne && base !== null \? \{ kind: "clientOver" as const, base \}/);
});

test("the dialog takes both toasts' words from the result, and has none of its own", () => {
  const dialog = readFileSync(new URL("../../src/features/table/SaveCopyDialog.tsx", import.meta.url), "utf8");
  assert.match(dialog, /formatOutcome\(made, label, name\(episodes\.client!\)\)/);
  assert.match(dialog, /formatOutcome\(made, label, null\)/);
  assert.doesNotMatch(dialog, /one change in Changes/);
});

test("the base folder's prompt names the target's own data file, an item's or a skill's, and its text files only when it has them", () => {
  const dialog = readFileSync(new URL("../../src/features/table/SaveCopyDialog.tsx", import.meta.url), "utf8");
  assert.match(dialog, /pickFolder\(`Choose the folder of Episode 8's \$\{baseWords\}`\)/);
  // A weapon list's base is named alone, keyed on the table, not on the file's name.
  assert.match(dialog, /choice\.base\[0\]\}\$\{overOne \? "" : choice\.base\.length > 1 \? " and its six text files" : ", which has no text files"\}/);
  assert.match(dialog, /const overOne = over && info\.schemaId === "ITM_";/);
  assert.doesNotMatch(dialog, /Choose the folder of Episode 8's DBItemData/);
});
