// "Code pages of open tables…": what each table's suggestion says, and that nothing is chosen beforehand.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { adviceWords, changedWords, misfits, missing, type PageAdvice } from "../../src/features/table/pageAdvice.ts";

const names: Record<string, string> = { "EUC-KR": "Korean (949)", "windows-1252": "Western European (1252)", "windows-1254": "Turkish (1254)", GBK: "Simplified Chinese (936)" };
const name = (label: string) => names[label] ?? label;
const advice = (texts: number, ...fits: [string[], number?][]): PageAdvice => ({ tableId: 1, codePage: "windows-1252", fixed: false, texts, fits: fits.map(([pages, unread = 0]) => ({ pages, unread })), sure: true, problem: null });

test("one page that fits is suggested by its name, with the texts that do not read in it", () => {
  assert.equal(adviceWords(advice(56, [["EUC-KR"]]), name), "Suggested: Korean (949).");
  assert.equal(adviceWords(advice(56, [["EUC-KR"], 1]), name), "Suggested: Korean (949). 1 of its 56 texts does not read in it.");
  // page_fit.rs `sure`: few texts, unread ones, or a page without an alphabet test.
  assert.equal(adviceWords({ ...advice(56, [["EUC-KR"]]), sure: false }, name), "Probably: Korean (949).");
});

test("texts that fit more than one page say so plainly, and whether the pages differ", () => {
  assert.equal(adviceWords(advice(9, [["windows-1252", "windows-1254"]]), name), "Fits more than one page, and each shows its texts the same: Western European (1252) or Turkish (1254).");
  assert.equal(adviceWords(advice(1, [["EUC-KR"]], [["GBK"]]), name), "Not sure: its text with a special letter fits more than one page, and they show different letters: Korean (949); or Simplified Chinese (936). Try one and read the names.");
});

test("a table without such letters, one no page fits and one that cannot be read say that", () => {
  assert.match(adviceWords(advice(0), name), /every page shows them the same/);
  assert.equal(adviceWords(advice(3), name), "No page fits its 3 texts with special letters well.");
  assert.match(adviceWords({ ...advice(0), problem: "the archive is closed" }, name), /could not be read: the archive is closed/);
});

test("only a table whose page is none of those that fit is marked", () => {
  assert.ok(misfits(advice(56, [["EUC-KR"]]), "windows-1252"));
  assert.ok(!misfits(advice(56, [["EUC-KR"]]), "EUC-KR"));
  assert.ok(!misfits(advice(1, [["EUC-KR"]], [["GBK"]]), "GBK") && !misfits(advice(0), "windows-1252"));
});

test("the button says what is missing, and a change says what it did", () => {
  assert.deepEqual([missing("", 0), missing("", 2), missing("GBK", 0), missing("GBK", 1)], ["Tick a table and choose a code page first", "Choose a code page first", "Tick a table first", null]);
  const said = (...why: (string | null)[]) => changedWords(why.map((w, tableId) => ({ tableId, why: w })));
  assert.equal(said(null, null), "Changed 2 tables.");
  assert.equal(said(null, "a"), "Changed 1 table. 1 table kept the page it had: the reason is below its name.");
  assert.equal(said("a", "b"), "Changed 0 tables. 2 tables kept the page they had: the reason is below each name.");
});

test("the window starts with no page and no table chosen, and changes only on its button", () => {
  const text = readFileSync("src/features/table/CodePages.tsx", "utf8");
  assert.match(text, /useState<ReadonlySet<number>>\(new Set\(\)\)/);
  assert.match(text, /const \[page, setPage\] = useState\(""\);/);
  assert.equal(text.match(/table_set_pages/g)?.length, 1);
  assert.match(text, /<WithReason reason=\{reason\}>\s*<Button tone="primary" disabled=\{busy \|\| reason !== null\} onClick=\{\(\) => void change\(\)\}/);
  // One table at a time, each named while it is read.
  assert.match(text, /invoke<PageAdvice \| null>\("table_page_advice", \{ tableId \}\)/);
  assert.match(text, /<p role="status"[^>]*>\{status\}<\/p>/);
  // Only the tables that did change are shown in the new page.
  assert.match(text, /setCodePageAll\(page, said\.filter\(\(c\) => c\.why === null\)/);
});

test("the project's page is shown only on the tables that took it, and those that kept theirs are named", () => {
  for (const file of ["src/features/Settings.tsx", "src/features/table/useTableActions.ts"]) {
    const text = readFileSync(file, "utf8");
    assert.match(text, /setCodePageAll\(codePage, changed\);\s+if \(kept\) [^\n]*toast\("warn", kept\)/, file);
  }
});
