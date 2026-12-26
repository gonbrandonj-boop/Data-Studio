// "Code pages of open tables…": what each table's suggestion says, and that nothing is chosen beforehand.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { AUTOMATIC, adviceWords, changedWords, clientWords, fromWords, misfits, missing, notKeptWords, sampleLines, siblingWords, UNSURE, type ClientPage, type PageAdvice } from "../../src/features/table/pageAdvice.ts";
import type { PageFrom } from "../../src/lib/api.ts";

const names: Record<string, string> = { "EUC-KR": "Korean (949)", "windows-1252": "Western European (1252)", "windows-1254": "Turkish (1254)", GBK: "Simplified Chinese (936)" };
const name = (label: string) => names[label] ?? label;
const advice = (texts: number, ...fits: [string[], number?][]): PageAdvice => ({ tableId: 1, codePage: "windows-1252", fixed: false, texts, fits: fits.map(([pages, unread = 0]) => ({ pages, unread, samples: [] })), sure: true, mixed: 0, problem: null });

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
  const said = (...why: (string | null)[]) => changedWords(why.map((w, tableId) => ({ tableId, why: w, notKept: null })));
  assert.equal(said(null, null), "Changed 2 tables.");
  assert.equal(said(null, "a"), "Changed 1 table. 1 table kept the page it had: the reason is below its name.");
  assert.equal(said("a", "b"), "Changed 0 tables. 2 tables kept the page they had: the reason is below each name.");
  // A table that took the page while its choice could not be written down says so, and counts as changed.
  assert.equal(changedWords([{ tableId: 1, why: null, notKept: "the folder cannot be written" }, { tableId: 2, why: null, notKept: null }]), "Changed 2 tables. For 1 table the choice could not be kept for the next time it opens: the reason is below its name.");
  assert.equal(notKeptWords({ tableId: 1, why: null, notKept: "the folder cannot be written" }), "The table has the page, but the choice could not be kept for the next time it opens: the folder cannot be written");
  assert.equal(notKeptWords({ tableId: 1, why: null, notKept: null }), null);
  assert.equal(notKeptWords({ tableId: 1, why: "it has edits", notKept: null }), null);
  assert.equal(notKeptWords(undefined), null);
  // Automatic is a choice of its own: the button needs no page beside it.
  assert.equal(missing(AUTOMATIC, 1), null);
});

test("texts that look written in another page are counted, and the page still stands", () => {
  assert.equal(adviceWords({ ...advice(56, [["EUC-KR"]]), mixed: 3 }, name), "Suggested: Korean (949). 3 of its 56 texts look written in another page, as rows left in another language are: they are shown wrong in this one.");
  assert.equal(adviceWords({ ...advice(56, [["EUC-KR"], 1]), mixed: 1 }, name), "Suggested: Korean (949). 1 of its 56 texts does not read in it. 1 of its 56 texts looks written in another page, as rows left in another language are: it is shown wrong in this one.");
  assert.match(UNSURE, /look written in another page/);
});

test("each answer shows the table's own texts as that page reads them", () => {
  const two: PageAdvice = { ...advice(2), fits: [{ pages: ["EUC-KR"], unread: 0, samples: ["검", "방패"] }, { pages: ["GBK"], unread: 0, samples: ["匐", "规菩"] }] };
  assert.deepEqual(sampleLines(two, name), ["In Korean (949): “검”  “방패”", "In Simplified Chinese (936): “匐”  “规菩”"]);
  // Pages that show every text the same are one answer, named by its first page; no texts, no line.
  assert.deepEqual(sampleLines({ ...advice(9), fits: [{ pages: ["windows-1252", "windows-1254"], unread: 0, samples: ["Épée"] }] }, name), ["In Western European (1252): “Épée”"]);
  assert.deepEqual(sampleLines(advice(9, [["windows-1252"]]), name), []);
  assert.deepEqual(sampleLines({ ...two, problem: "the archive is closed" }, name), []);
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
  // Automatic for the ticked tables is the studio's own call, and each table is then asked what it has.
  assert.match(text, /<option value=\{AUTOMATIC\}>Automatic: no page chosen for them<\/option>/);
  assert.match(text, /const said = auto \? await automatic\(chosen\) : await invoke<PageChange\[\]>\("table_set_pages"/);
  assert.match(text, /invoke<PageChange\[\]>\("table_reset_pages", \{ tableIds: ids \}\)/);
  // Redo of such a change gives them back to Automatic again, never a page chosen by hand.
  assert.match(text, /if \(undone && auto\) \{[\s\S]*?await automatic\(pages\.map\(\(\[id\]\) => id\)\)/);
  // The texts each answer shows are under the advice.
  assert.match(text, /sampleLines\(a, name\)\.map/);
  // A page chosen for tables is said to be kept, not to hold only while they are open.
  assert.doesNotMatch(text, /holds while they are open/);
  assert.match(text, /is kept for those tables, also the next time they open/);
});

test("the project's page is shown only on the tables that took it, and those that kept theirs are named", () => {
  const text = readFileSync("src/features/Settings.tsx", "utf8");
  assert.match(text, /setCodePageAll\(codePage, changed, "project"\);\s+if \(kept\) [^\n]*toast\("warn", kept\)/);
});

test("another open table of the same texts that keeps its page, or whose choice was not kept, is named", () => {
  const title = (id: number) => `Table ${id}`;
  // The table asked is first and is said apart; one that followed says nothing.
  assert.deepEqual(siblingWords([{ tableId: 1, why: "it has edits", notKept: null }, { tableId: 2, why: null, notKept: null }], title), []);
  const [kept, lost] = siblingWords([
    { tableId: 1, why: null, notKept: null },
    { tableId: 2, why: "it has edits that are not saved", notKept: null },
    { tableId: 3, why: null, notKept: "the setup file could not be written" },
  ], title);
  assert.equal(kept, "Table 2 is open on the same texts and keeps the page it had: it has edits that are not saved. What is typed there is still written in that page: save or undo its edits, then choose the page again.");
  assert.equal(lost, "Table 3: The table has the page, but the choice could not be kept for the next time it opens: the setup file could not be written");
  // The table's own selector says them, for a page chosen and for Automatic.
  const text = readFileSync("src/features/table/useTableActions.ts", "utf8");
  assert.equal(text.match(/for \(const words of siblingWords\(all, titleOf\)\) toast\("warn", words\);/g)?.length, 2);
});

test("a table's own selector changes that table and no other file's, and says why when it keeps its page", () => {
  const text = readFileSync("src/features/table/useTableActions.ts", "utf8");
  assert.match(text, /invoke<PageChange\[\]>\("table_set_pages", \{ tableIds: \[tableId\], label \}\)/);
  assert.match(text, /if \(said\?\.why != null\) toast\("warn", `The code page was not changed: \$\{said\.why\}\.`\)/);
  // Not the project's page, which every open table of every client would take.
  assert.doesNotMatch(text, /tableSetCodePage/);
  // Automatic takes the table's own choice away, and the table is asked what it has then.
  assert.match(text, /if \(label === AUTOMATIC\) \{\s+const all = await invoke<PageChange\[\]>\("table_reset_pages", \{ tableIds: \[tableId\] \}\);/);
  // The answer also names every other open table of the same text file: each that changed is asked, not this one alone.
  assert.match(text, /for \(const c of all\.filter\(\(c\) => c\.why === null\)\) \{\s+const now = await api\.tableInfo\(c\.tableId\)\.catch\(\(\) => null\);\s+if \(now\) useApp\.getState\(\)\.setCodePageAll\(now\.codePage, \[c\.tableId\], now\.pageFrom, now\.pageUnsure\);/);
  assert.match(text, /const took = all\.filter\(\(c\) => c\.why === null\)\.map\(\(c\) => c\.tableId\);\s+if \(took\.length\) useApp\.getState\(\)\.setCodePageAll\(label, took, "table"\);/);
  const select = readFileSync("src/features/table/Toolbar.tsx", "utf8").match(/export function CodePageSelect[\s\S]*?\n}\n/)?.[0] ?? "";
  // A page chosen for the table shows as that page; any other shows as Automatic with the page it gave.
  assert.match(select, /value=\{byHand \? info\.codePage : AUTOMATIC\}/);
  assert.match(select, /<option value=\{AUTOMATIC\}>\{byHand \? "Automatic" : `Automatic: \$\{now\}`\}<\/option>/);
  assert.match(select, /is kept for this table, also the next time it opens, until Automatic is chosen/);
});

test("a language's own page is chosen in the sheet for that file alone, and the sheet is read again", () => {
  const text = readFileSync("src/features/legacy/TextSheet.tsx", "utf8");
  assert.match(text, /invoke<EntryPage>\("legacy_table_page_set", \{ id: archiveId, entry: l\.entry, label: label === AUTOMATIC \? null : label \}\)/);
  assert.match(text, /value=\{l\.pageFrom === "table" \? l\.page : AUTOMATIC\}/);
  // Only a language that is a table's file has a page of its own; a message file has none.
  assert.match(text, /sheet\.languages\.map\(\(l\) => l\.pageFrom && \(/);
  assert.match(text, /await read\(\);\s+\} catch \(e\) \{\s+toast\("error", `The code page was not changed: \$\{errorMessage\(e\)\}`\);/);
  // The page the language has is always among the options, also before the list of pages is read; a list that cannot
  // be read is said, and Read again asks for it once more.
  assert.match(text, /\{l\.pageFrom === "table" && !pages\.some\(\(\[label\]\) => label === l\.page\) && <option value=\{l\.page\}>/);
  assert.match(text, /projectCodePages\(\)\.then\(setPages, \(e: unknown\) => setNoPages\(errorMessage\(e\)\)\)/);
  assert.match(text, /\{noPages && <span role="alert"/);
  assert.match(text, /\(void read\(\), noPages && readPages\(\)\)\}>Read again/);
  // Of two readings only the newest is shown, whichever answers last.
  assert.match(text, /const mine = \+\+reading\.current;[\s\S]*?if \(mine !== reading\.current\) return s;\s+const was[\s\S]*?void \(mine === reading\.current && setError/);
  // The way out it names is its own control, not the client's page.
  assert.doesNotMatch(text, /set the client's code page before typing here/);
});

test("where a table's page came from is said in words, for each of the six", () => {
  const from: PageFrom[] = ["table", "client", "project", "texts", "clientTexts", "default"];
  const words = from.map(fromWords);
  assert.deepEqual(words, ["chosen for this table", "chosen for its client", "the project's", "told by its own texts", "told by its client's large tables", "nothing told it"]);
  assert.equal(new Set(words).size, 6);
});

test("a client's page says whether it was chosen, told or not told", () => {
  const client = (chosen: string | null, codePage: string, from: PageFrom): ClientPage => ({ chosen, codePage, from, codePages: [], changed: [], kept: null });
  assert.equal(clientWords(client("GBK", "GBK", "client"), name), "Every table of this client is read and written in Simplified Chinese (936), also the next time it opens.");
  assert.equal(clientWords(client(null, "EUC-KR", "clientTexts"), name), "Its large tables' texts tell Korean (949). A table whose own texts tell another page takes that one.");
  assert.equal(clientWords(client(null, "windows-1254", "project"), name), "Its tables take the project's page, Turkish (1254).");
  assert.equal(clientWords(client(null, "windows-1252", "default"), name), "Its texts tell no page: a table opens in Western European (1252) unless its own texts tell another.");
});

test("each open client has its own selector, with Automatic, and its tables are asked what they took", () => {
  const text = readFileSync("src/features/table/CodePages.tsx", "utf8");
  assert.match(text, /invoke<ClientPage>\("legacy_client_page", \{ id \}\)/);
  // Automatic is no page: the backend then lets the texts tell it.
  assert.match(text, /invoke<ClientPage>\("legacy_client_page_set", \{ id, label: label \|\| null \}\)/);
  assert.match(text, /<option value="">Automatic<\/option>/);
  assert.match(text, /said\.changed\.map\(\(tableId\) => api\.tableInfo\(tableId\)/);
  // Undo gives a table the page it had and where that had come from; Redo's page is one chosen by hand.
  assert.match(text, /lost = await put\(pages, undone \? null : told\);/);
  assert.match(text, /const \[from, unsure\] = told \? told\[at\]! : \(\["table", false\] as const\);/);
  assert.match(text, /told: ids\.map\(\(id\) => \[tables\[id\]!\.pageFrom, tables\[id\]!\.pageUnsure\]\)/);
  // Back on Automatic a table may be one nothing tells the page of again: it says so again.
  assert.match(text, /setCodePageAll\(info\.codePage, \[info\.tableId\], info\.pageFrom, info\.pageUnsure\)/);
  assert.match(text, /value=\{client\.chosen \?\? ""\}/);
  // No table is said to be unable to change its page any more.
  assert.doesNotMatch(text, /keeps the page it was opened with/);
  const select = readFileSync("src/features/table/Toolbar.tsx", "utf8").match(/export function CodePageSelect[\s\S]*?\n}\n/)?.[0] ?? "";
  assert.match(select, /fromWords\(info\.pageFrom\)/);
  assert.doesNotMatch(select, /disabled/);
});

test("a table whose texts may be shown wrong says so in its header, and only then", () => {
  const text = readFileSync("src/features/table/FileHeader.tsx", "utf8");
  assert.match(text, /\{info\.pageUnsure && \(\s+<Button tone="ghost" className="text-warn" title=\{UNSURE\} onClick=\{dialog\(setCodePages, "open the code pages"\)\}>\s+Check code page/);
  assert.match(UNSURE, /may be shown wrong/);
  assert.match(UNSURE, /No byte of the file changes/);
  // A page that was chosen is unsure no longer, in every table the choice reached.
  const store = readFileSync("src/stores/app.ts", "utf8");
  assert.match(store, /setCodePageAll: \(label, ids, from, unsure = false\) =>/);
  assert.match(store, /codePage: label, pageFrom: from \?\? t\.pageFrom, pageUnsure: unsure/);
});
