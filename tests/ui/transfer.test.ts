import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { exportName, importDone, importPage, importTargets, isLanguageFile, planKey, textsGoTo, whyNotApply } from "../../src/features/table/transfer.ts";
import type { CellKind, ColumnView, ImportPlan } from "../../src/lib/api.ts";

const c = (key: string, kind: CellKind): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null });

test("import targets: the row number, the key, then the editable typed columns", () => {
  const cols: ColumnView[] = [c("key", "integer"), c("name", "utf8"), { ...c("fixed", "integer"), editable: false }, c("rows", "list")];
  assert.deepEqual(importTargets(cols, "key", []).map((t) => t.value), ["#", "key", "name"]);
  assert.deepEqual(importTargets(cols, null, []).map((t) => t.value), ["#", "key", "name"]);
  assert.deepEqual(importTargets(cols, null, ["fixed"]).map((t) => t.value), ["#", "key", "name", "fixed"], "a locked key is compared with the row");
  assert.deepEqual(importTargets(cols, "key", []).map((t) => t.label), ["# (row number)", "key (matches rows)", "name"]);
});

test("export names keep today's rule", () => {
  assert.equal(exportName("Item\\Item.SData", ["items"], "csv"), "Item.SData-items.csv");
  assert.equal(exportName("x.ITM", [], "tsv"), "x.ITM-root.tsv");
});

test("an SData file is read as a language file, any other as rows", () => {
  assert.equal(isLanguageFile("C:\\v68\\DBItemText_GER.SData"), true);
  assert.equal(isLanguageFile("DBItemText_GER.sdata"), true);
  for (const file of ["items.csv", "items.tsv", "DBItemText_GER.SData.csv", "sdata"]) assert.equal(isLanguageFile(file), false, file);
});

test("a language import says what else its texts reach", () => {
  const file = (format: string) => ({ file: "C:/v68/DBItemData.SData", format });
  assert.equal(textsGoTo(file(".SData, Episode 8, texts from DBItemText_USA.SData")), "Saving writes them into DBItemText_USA.SData.");
  assert.equal(textsGoTo(file(".SData, Episode 5 and 6")), null);
});

const plan = { problems: [], changes: 3, added: 0 } as unknown as ImportPlan;
const canApply = (a: Parameters<typeof whyNotApply>[0]) => whyNotApply(a) === null;
const ok = { plan, planKey: "k", choicesKey: "k", error: null, busy: false, refused: false };

test("planKey changes with every choice", () => {
  const base = { format: "csv" as const, header: true, mapping: null, add: false };
  assert.equal(planKey(base), planKey({ ...base }));
  assert.notEqual(planKey(base), planKey({ ...base, format: "tsv" }));
  assert.notEqual(planKey(base), planKey({ ...base, header: false }));
  assert.notEqual(planKey(base), planKey({ ...base, add: true }));
  assert.notEqual(planKey(base), planKey({ ...base, mapping: ["#"] }));
});

test("an import that cannot be applied says why, the first problem in its own words", () => {
  const of = (p: Partial<ImportPlan>) => whyNotApply({ ...ok, plan: { problems: [], moreProblems: 0, changes: 0, added: 0, ...p } as unknown as ImportPlan });
  assert.equal(whyNotApply({ ...ok, error: "The file is open elsewhere" }), "The file is open elsewhere");
  assert.equal(whyNotApply({ ...ok, plan: null }), "Reading the file…");
  assert.equal(whyNotApply({ ...ok, choicesKey: "other" }), "Reading the file…");
  assert.equal(of({ problems: [{ message: "Row 3: level is no number" }] as never }), "Row 3: level is no number");
  assert.equal(of({ problems: [{ message: "Row 3: level is no number" }, { message: "b" }] as never, moreProblems: 1_200 }), "Row 3: level is no number (and 1,201 more, listed above)");
  assert.equal(of({}), "Nothing to apply: the table has these values already.");
  assert.equal(of({ skipped: [{ reason: "not in the table", count: 2, items: [] }] } as never), "Nothing to apply: no row of the file changes the table.");
});

test("apply gate: only a current, clean, idle, unrefused plan with changes", () => {
  assert.equal(canApply(ok), true);
  assert.equal(canApply({ ...ok, choicesKey: "other" }), false);
  assert.equal(canApply({ ...ok, plan: null }), false);
  assert.equal(canApply({ ...ok, error: "No such file" }), false);
  assert.equal(canApply({ ...ok, busy: true }), false);
  assert.equal(canApply({ ...ok, refused: true }), false);
  assert.equal(canApply({ ...ok, plan: { problems: [{}], changes: 3, added: 1 } as unknown as ImportPlan }), false);
  assert.equal(canApply({ ...ok, plan: { problems: [], changes: 0, added: 0 } as unknown as ImportPlan }), false);
  assert.equal(canApply({ ...ok, plan: { problems: [], changes: 0, added: 1 } as unknown as ImportPlan }), true, "only new rows");
});
test("an import says what it changed and what it added", () => {
  assert.equal(importDone(1, 0), "Imported 1 changed cell (one undo step)");
  assert.equal(importDone(0, 2), "Imported 2 new rows (one undo step)");
  assert.equal(importDone(3, 1), "Imported 3 changed cells and 1 new row (one undo step)");
});
test("an import names the page a language file was read in, and says a guess as one before anything is applied", () => {
  assert.equal(importPage({ codePage: null, pageUnsure: false }), null, "a file of rows has no page of its own");
  assert.deepEqual(importPage({ codePage: "EUC-KR", pageUnsure: false }), { guess: false, words: "The file's texts are read as EUC-KR." });
  const guess = importPage({ codePage: "windows-1252", pageUnsure: true })!;
  assert.equal(guess.guess, true);
  assert.match(guess.words, /^The code page of this file is not certain: its texts are read as windows-1252, and either nothing settles that or they look written in another page\./);
  assert.match(guess.words, /do not import\. Open that file as a table, choose its code page there, then import again\./);
  // The dialog shows it above the sample, a guess as a warning that is read out.
  const dialog = readFileSync("src/features/table/ImportDialog.tsx", "utf8");
  assert.match(dialog, /const page = plan \? importPage\(plan\) : null;/);
  assert.match(dialog, /\{page && <p role=\{page\.guess \? "alert" : undefined\}/);
});
