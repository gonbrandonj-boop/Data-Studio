// The words of the windows on an old server's monsters (src/features/legacy/monsterWords.ts).
import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import type { Compared, Script, Unfit } from "../../src/lib/legacy/monsterExApi.ts";
import { CATCH_UP, comparedWords, differsKey, isNothing, onlyWords, removedText, scriptText, twoBytesText, unfitText } from "../../src/features/legacy/monsterWords.ts";

const script = (counts: Partial<Script["counts"]>): Script => ({ counts: { added: 0, changed: 0, removed: [], places: 0, ...counts }, bytes: 0, notes: [] });

test("a script of everything says first that it empties both tables", () => {
  for (const form of ["everything", "shStudio"] as const) {
    const text = scriptText(form, script({ added: 5055, places: 45495 }));
    assert.match(text, /^It empties Mobs and MobItems first/);
    assert.match(text, /5,055 monsters and 45,495 drop places/);
  }
});

test("a script of changes says what it does and leaves out what it does not do", () => {
  const changes = script({ changed: 1, places: 2, removed: [[4, "Owl"], [9, ""]] });
  assert.equal(scriptText("changes", changes), "It changes 1 monster, changes 2 drop places, removes 2 monsters. Every other row stays as the server has it.");
  assert.equal(removedText(changes.counts.removed), "4 Owl, 9");
  assert.ok(isNothing(script({})) && !isNothing(changes));
  assert.equal(scriptText("changes", script({})), "Nothing differs: there is no script to save.");
});

test("the comparison counts what both have, what is shown and what one side lacks", () => {
  const line = { row: 3, id: 4, name: "Owl", column: "hp", other: "HP", here: "1", there: "2", none: false, noRoom: false };
  const compared = { both: 5055, differences: [line], total: 4000 } as unknown as Compared;
  assert.equal(comparedWords(compared), "5,055 monsters in both: 4,000 values differ, the first 1 shown.");
  assert.equal(comparedWords({ ...compared, differences: [], total: 0 }), "5,055 monsters in both: nothing differs.");
  assert.equal(onlyWords(["3 Fox"], 61, "Monster.SData"), "Only in Monster.SData (61): 3 Fox and 60 more");
  assert.equal(onlyWords([], 0, "Monster.SData"), null);
  assert.notEqual(differsKey(line), differsKey({ ...line, column: "level" }));
});

test("the script's window names the two ways to catch up as their controls are called", () => {
  const window = readFileSync("src/features/legacy/MonsterScript.tsx", "utf8");
  const menu = readFileSync("src/features/table/MoreMenu.tsx", "utf8");
  for (const [name, source] of [["Another file…", window], ["Compare with the client or the database…", menu]] as const) assert.ok(CATCH_UP.includes(name) && source.includes(name), name);
  assert.ok(window.includes("{CATCH_UP}"));
});

test("the numbers a new file has no room for are counted in plain words", () => {
  const money: Unfit = { id: 872, name: "Boss", column: "money1", server: "90000", file: 65535 };
  assert.equal(unfitText([money]), "1 value is too large for this file.");
  assert.equal(unfitText(Array<Unfit>(1200).fill(money)), "1,200 values are too large for this file.");
  assert.equal(unfitText([money, { ...money, server: "-1", file: 0 }]), "2 values are too large or too small for this file.");
  assert.equal(twoBytesText([money]), "The file gives these values two bytes, at most 65,535. shStudio writes such numbers cut off without saying so: 90,000 becomes 24,464.");
  assert.equal(twoBytesText([{ ...money, server: "-1", file: 0 }, { ...money, column: "rate1", server: "5000000000", file: 4294967295 }]), null);
  assert.ok(readFileSync("src/features/legacy/MonsterMake.tsx", "utf8").includes("{twoBytes && <p>{twoBytes}</p>}"));
});

test("making the file sends back the list that was shown, also after the question about the file there", () => {
  const window = readFileSync("src/features/legacy/MonsterMake.tsx", "utf8");
  assert.ok(window.includes("make(unfit.to, unfit.list)}>Make it with the largest number the file can hold<"));
  assert.ok(window.includes('make({ kind: "client", replace: true }, agreed)'));
  // A first try agrees to nothing.
  assert.ok(window.includes('make({ kind: "client", replace: false })}') && window.includes('make({ kind: "file", path })'));
});

test("Tick all leaves out what cannot be taken", () => {
  const window = readFileSync("src/features/legacy/MonsterCompare.tsx", "utf8");
  assert.ok(window.includes("lines.filter((d) => !d.none && !d.noRoom)"));
});
