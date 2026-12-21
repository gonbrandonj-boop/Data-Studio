import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { baseSummary, gapMeaning, gapTitle, languageName, pageWords, rowsText, type LanguageReport, type Report } from "../../src/lib/legacy/translations.ts";

const language = (tag: string, more: Partial<LanguageReport> = {}): LanguageReport => ({ language: tag, file: `Data\\BinarySData\\DBItemText_${tag}.SData`, rows: 10, missing: 0, empty: 0, same: 0, fine: 10, unused: 0, doubled: 0, ...more });

test("a language is named by its name and its file's ending, one the studio does not know by the ending alone", () => {
  assert.equal(languageName("GER"), "German (GER)");
  assert.equal(languageName("germany"), "German (GERMANY)");
  assert.equal(languageName("KOR"), "KOR");
  assert.equal(languageName(""), "no language");
});

test("the compared language is the measure: only what its own file lacks or holds too much of is said", () => {
  const report: Report = { records: 1234, columns: ["name"], base: language("USA"), others: [] };
  assert.equal(baseSummary(report), "1,234 records. English (USA): a row for every record.");
  assert.equal(
    baseSummary({ ...report, records: 1, base: language("USA", { missing: 9, unused: 1, doubled: 2 }) }),
    "1 record. English (USA): 9 records without a row, 1 row no record uses, 2 rows that repeat a key.",
  );
});

test("a gap's heading and meaning name both languages", () => {
  assert.deepEqual([gapTitle("missing", "English"), gapTitle("empty", "English"), gapTitle("same", "English")], ["No row", "Empty text", "Same as English"]);
  assert.ok(gapMeaning("same", "German", "English").includes("most likely never translated"));
  assert.ok(gapMeaning("same", "German", "English").includes("Names that are the same in both languages"), "a count that is not all work to do says so");
  assert.ok(gapMeaning("missing", "German", "English").includes("has no row for"));
});

test("the rows of a gap copy as a sheet a translator can fill: key, then each column in both languages", () => {
  const text = rowsText(["name", "desc"], "USA", "GER", [
    { key: [1, 2], base: ["Sword", "Sharp\tand \"old\""], here: [] },
    { key: [7], base: ["Axe", "line\none"], here: ["Axt", ""] },
  ]);
  assert.equal(text, [
    "key\tname (USA)\tdesc (USA)\tname (GER)\tdesc (GER)",
    "1:2\tSword\t\"Sharp\tand \"\"old\"\"\"\t\t",
    "7\tAxe\t\"line\none\"\tAxt\t",
  ].join("\r\n"));
  assert.equal(rowsText(["name"], "USA", "GER", []), "key\tname (USA)\tname (GER)");
});

test("a page of a gap says which rows it shows", () => {
  assert.equal(pageWords(0, 0, 0), "None");
  assert.equal(pageWords(0, 3, 3), "3 records");
  assert.equal(pageWords(0, 1, 1), "1 record");
  assert.equal(pageWords(200, 200, 1234), "201 to 400 of 1,234");
});

test("the dialog only reads: it asks the two commands, and opens the table in a language through the page's own way", () => {
  const page = readFileSync(new URL("../../src/features/legacy/Translations.tsx", import.meta.url), "utf8");
  assert.ok(page.includes('invoke<Report | null>("legacy_translations"'));
  assert.ok(page.includes('invoke<RowsPage>("legacy_translation_rows"'));
  assert.ok(!/legacy_save|table_set|tableSet|stage/i.test(page), "nothing here writes");
  const list = readFileSync(new URL("../../src/features/legacy/ClientTables.tsx", import.meta.url), "utf8");
  assert.ok(list.includes("table.texts.length > 0 &&"), "only a table with text files has the button");
  assert.ok(list.includes('lazy(() => import("./Translations"))'), "and the dialog loads when it is first opened");
});
