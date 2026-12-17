import { test } from "node:test";
import assert from "node:assert/strict";
import { copyToOpen, shortFormat } from "../../src/features/table/copyFormats.ts";

test("the header names a file's format in short words", () => {
  const short = (format: string) => shortFormat({ format });
  assert.equal(short(".SData, Episode 5 and 6"), "Episode 5 and 6");
  assert.equal(short(".SData, Episode 5 and 6, not encrypted"), "Episode 5 and 6");
  assert.equal(short(".SData, Episode 5.4"), "Episode 5.4");
  assert.equal(short(".SData, Episode 8, texts from DBItemText_USA (2).SData"), "Episode 8");
  assert.equal(short(".SData, Episode 8, no text file"), "Episode 8");
  assert.equal(short(".SData, Episode 8"), "Episode 8");
  for (const signature of ["MO2", "MO3", "MO4", "ITM", "IT2", "pandaIT2", "ML2", "AL3"]) assert.equal(short(`.MON (${signature})`), signature);
  assert.equal(short("Server map (.svmap)"), ".svmap");
});
test("of a copy the file opens that the studio opens for the table", () => {
  const open = (...names: string[]) => copyToOpen(names.map((n) => `C:\\out\\${n}`)).file?.slice("C:\\out\\".length);
  assert.equal(open("Skill.SData", "NpcSkill.SData"), "Skill.SData");
  // The text file says which language, and its data file is the copy's.
  assert.equal(open("DBItemData.SData", "DBItemText_GER.SData"), "DBItemText_GER.SData");
  assert.equal(open("NPC\\NpcQuest.SData", "NPC\\NpcQuestTrans_USA.SData"), "NPC\\NpcQuestTrans_USA.SData");
  assert.equal(open("BinarySData\\DBSkillData.SData", "BinarySData\\DBSkillText_USA.SData", "BinarySData\\DBNpcSkillData.SData", "BinarySData\\DBNpcSkillText_USA.SData"), "BinarySData\\DBSkillText_USA.SData");
  assert.equal(open("DBItemData.SData", "DBItemText_GER.SData", "DBItemText_USA.SData"), "DBItemData.SData");
  assert.equal(open("DBItemData (2).SData"), "DBItemData (2).SData");
  assert.equal(open(), undefined);
});

test("a renamed Episode 8 pair is not opened, and the message says which file to open", () => {
  // By its data file it could get another language's texts, by its text file another data file.
  for (const [data, text] of [["DBItemData (2).SData", "DBItemText_GER.SData"], ["NpcQuest-old.SData", "NpcQuestTrans_GER.SData"]] as const) {
    const { file, why } = copyToOpen([`C:\\out\\${data}`, `C:\\out\\${text}`]);
    assert.equal(file, undefined);
    assert.match(why!, /^The copy was saved, but not opened: /);
    assert.ok(why!.includes(data) && why!.endsWith(`open ${text}`), why);
  }
  assert.equal(copyToOpen(["C:\\out\\DBItemData.SData", "C:\\out\\DBItemText_GER.SData"]).why, undefined);
});
