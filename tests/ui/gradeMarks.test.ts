// The user's own names of the drop grades.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { changedOf, markOf, markWords, NO_MARK } from "../../src/features/table/gradeBags.ts";

const boss = { name: "Boss", color: "#d4a017", note: "Last room", tier: "S" };

test("only the fields that were changed are sent", () => {
  assert.deepEqual(changedOf(boss, { name: "Boss ", tier: "A" }), { tier: "A" });
  assert.deepEqual(changedOf(boss, { color: "" }), { color: "" });
  assert.deepEqual(changedOf(boss, {}), {});
});

test("a grade is found however its number is typed, and a color alone has words", () => {
  const names = { grades: { 7: boss }, readOnly: null };
  assert.deepEqual([7, "7", "007", " 7 "].map((g) => markOf(names, g).name), ["Boss", "Boss", "Boss", "Boss"]);
  assert.equal(markOf(names, ""), NO_MARK);
  assert.equal(markOf(names, "x"), NO_MARK);
  assert.equal(markWords(boss), "Boss, tier S");
  assert.equal(markWords({ ...NO_MARK, color: "#d4a017" }), "color #d4a017");
  assert.equal(markWords(NO_MARK), "");
});

test("closing the studio leaves the field first, waits for its save, and a save that failed keeps its text", () => {
  const read = (file: string) => readFileSync(new URL(`../../src/${file}`, import.meta.url), "utf8");
  const close = read("App.tsx").split("win.onCloseRequested(")[1]!;
  const at = ["valueBeingEdited(", ".blur()", "= useApp.getState();", "runningWrites()", "typedToasts(toasts)"].map((part) => close.indexOf(part));
  assert.ok(at.every((place, i) => place > (at[i - 1] ?? -1)), String(at));
  assert.match(read("features/table/gradeMarks.ts"), /written\(\(\) => inTurn\(TURN, \(\) => invoke<GradeNames>\("grade_names_put"/);
  assert.match(read("features/table/GradeName.tsx"), /Not saved: .*, true\)/);
});
