import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  NOTHING_SAID, NO_HISTORY, brokenAs, carried, fields, filterCounts, filterTitle, filtersOf, flagsOf, keyOf, marksApart, marksWords, pasted, pending, pendingWords, placed, redone, rowFlags, rowsOf, saidOf, seenOf, sheetText, stepped, textOf, typed, undone,
  type Ctx, type Edits, type Sheet, type SheetLanguage,
} from "../../src/lib/legacy/textSheet.ts";

const language = (tag: string, entry: number, texts: (string | null)[], more: Partial<SheetLanguage> = {}): SheetLanguage => ({
  language: tag, file: `Data\\BinarySData\\DBMonsterText_${tag}.SData`, entry, page: "windows-1252", pageUnsure: false, pageFrom: "clientTexts", readOnly: null, seen: `seen${entry}`,
  texts, bytes: texts.map((t) => t?.length ?? 0), locked: {}, unheld: {}, marks: {}, ...more,
});

/** Four monsters' names: German lacks one, repeats English for one, and has another mark in one. */
const sheet = (): Sheet => ({
  table: "Data\\BinarySData\\DBMonsterData.SData",
  cells: ["1", "2", "3", "4"].map((id) => ({ id: `monsters/${id}/name`, record: id, field: "name" })),
  languages: [
    language("USA", 10, ["Wolf", "Bear", "Kill {count} foxes", "Owl"], { marks: { 2: ["{count}"] } }),
    language("GER", 11, ["Wolf (de)", "", "Töte {anzahl} Füchse", "Owl"], { marks: { 2: ["{anzahl}"] }, locked: { 3: "Two rows share this key." } }),
  ],
});
const ctx = (edits: Edits = new Map(), s = sheet()): Ctx => ({ sheet: s, edits, said: NOTHING_SAID, base: 0 });
const ger = (n: number) => keyOf(11, `monsters/${n}/name`);

test("a text is the file's until one is typed, and typed back to the file's it is no edit", () => {
  const s = sheet();
  let edits: Edits = new Map();
  assert.equal(textOf(s, edits, 1, 1), "");
  edits = typed(edits, ger(2), "Bär", "");
  assert.equal(textOf(s, edits, 1, 1), "Bär");
  assert.deepEqual(pending(s, edits), [{ entry: 11, id: "monsters/2/name", text: "Bär" }]);
  edits = typed(edits, ger(2), "", "");
  assert.equal(edits.size, 0);
  assert.deepEqual(seenOf(s), { 10: "seen10", 11: "seen11" });
});

test("what each text lacks beside the compared language", () => {
  const c = ctx();
  assert.deepEqual(flagsOf(c, 1, 0), []);
  assert.deepEqual(flagsOf(c, 1, 1), ["empty"]);
  assert.deepEqual(flagsOf(c, 1, 2), ["marks"]);
  assert.deepEqual(flagsOf(c, 1, 3), ["locked", "same"]);
  assert.deepEqual(flagsOf(c, 0, 1), [], "the compared language is the measure");
  assert.deepEqual(marksApart(["{count}", "%d"], ["%d", "{anzahl}"]), [{ mark: "{count}", base: 1, here: 0 }, { mark: "{anzahl}", base: 0, here: 1 }]);
  assert.equal(marksWords(marksApart(["{count}"], []), "English"), "{count}: 1 in English, none here");
});

test("a typed text's marks and refusal are the studio's answer, and none is guessed before it comes", () => {
  const edits: Edits = new Map([[ger(3), "Töte Füchse"], [ger(1), "W\u0142k"]]);
  const before = ctx(edits);
  assert.deepEqual(flagsOf(before, 1, 2), ["changed"], "no answer yet: its marks are not called different");
  const said = saidOf({
    changes: [{ entry: 11, id: "monsters/3/name", before: "Töte {anzahl} Füchse", after: "Töte Füchse", bytesBefore: 20, bytesAfter: 11, marks: [] }],
    refused: [{ entry: 11, id: "monsters/1/name", why: "Western European (1252) has no bytes for \u0142" }],
    notes: [], files: [], staged: null,
  });
  const after: Ctx = { ...before, said };
  assert.deepEqual(flagsOf(after, 1, 2), ["changed", "marks"]);
  assert.deepEqual(flagsOf(after, 1, 0), ["changed", "refused"]);
  // What refuses a language as a whole is on every text typed in it.
  const whole = saidOf({ changes: [], refused: [{ entry: 11, id: null, why: "changed since the sheet read it" }], notes: [], files: [], staged: null });
  assert.deepEqual(flagsOf({ ...before, said: whole }, 1, 2), ["changed", "refused"]);
});

test("the filters count rows and show them; a search looks in records, fields and the shown texts", () => {
  const c = ctx(new Map([[ger(2), "Bär"]]));
  const flags = rowFlags(c, [0, 1]);
  assert.deepEqual(filterCounts(flags), { all: 4, empty: 0, same: 1, marks: 1, problems: 0, changed: 1 });
  assert.deepEqual(rowsOf(c, flags, "changed", "", [0, 1]), [1]);
  assert.deepEqual(rowsOf(c, flags, "all", "bär", [0, 1]), [1]);
  assert.deepEqual(rowsOf(c, flags, "all", "bär", [0]), [], "a hidden language is not searched");
  assert.deepEqual(rowsOf(c, flags, "all", "  OWL ", [0, 1]), [3]);
  assert.deepEqual(rowsOf(c, flags, "all", "name", [0]), [0, 1, 2, 3]);
  assert.deepEqual(filtersOf(sheet()), ["all", "empty", "same", "marks", "problems", "changed"]);
  assert.equal(filterTitle("empty", "English"), "Empty, not in English");
});

test("a sheet of one language has nothing to compare with: its empty texts are still found", () => {
  const one: Sheet = { table: "Data\\Item\\Item.SData", cells: sheet().cells.slice(0, 2), languages: [language("", 5, ["Sword", ""], { unheld: { 0: "\ufffd" } })] };
  const c: Ctx = { sheet: one, edits: new Map(), said: NOTHING_SAID, base: -1 };
  assert.deepEqual(filtersOf(one), ["all", "empty", "marks", "problems", "changed"]);
  const flags = rowFlags(c, [0]);
  assert.deepEqual(filterCounts(flags), { all: 2, empty: 1, same: 0, marks: 0, problems: 1, changed: 0 });
  assert.equal(filterTitle("empty", null), "Empty");
  assert.equal(filterTitle("marks", null), "Marks changed");
});

test("with nothing to compare it with, a typed text is held against the marks of the text it had", () => {
  const one: Sheet = { table: "sysmsg-uni.txt", cells: [{ id: "7", record: "7", field: "" }], languages: [language("", 5, ["Hello <name>"], { marks: { 0: ["<name>"] } })] };
  const edits: Edits = new Map([[keyOf(5, "7"), "Hallo"]]);
  const change = { entry: 5, id: "7", before: "Hello <name>", after: "Hallo", bytesBefore: 24, bytesAfter: 10, marks: [] as string[] };
  const asked: Ctx = { sheet: one, edits, said: NOTHING_SAID, base: -1 };
  assert.deepEqual(flagsOf(asked, 0, 0), ["changed"], "not before the studio answered");
  const answered: Ctx = { ...asked, said: saidOf({ changes: [change], refused: [], notes: [], files: [], staged: null }) };
  assert.deepEqual(flagsOf(answered, 0, 0), ["changed", "marks"]);
  const kept: Ctx = { ...asked, said: saidOf({ changes: [{ ...change, marks: ["<name>"] }], refused: [], notes: [], files: [], staged: null }) };
  assert.deepEqual(flagsOf(kept, 0, 0), ["changed"]);
});

test("typing is taken back and made again; a paste is one step", () => {
  let edits: Edits = new Map();
  let history = NO_HISTORY;
  edits = typed(edits, ger(2), "Bär", "");
  history = stepped(history, [{ key: ger(2), before: undefined, after: "Bär" }]);
  history = stepped(history, [{ key: ger(2), before: "Bär", after: "Bär" }]);
  assert.equal(history.done.length, 1, "a step that changes nothing is none");
  const group = [{ key: ger(1), before: undefined, after: "Wolf 2" }, { key: ger(2), before: "Bär", after: "Braunbär" }];
  edits = new Map([[ger(1), "Wolf 2"], [ger(2), "Braunbär"]]);
  history = stepped(history, group);
  const back = undone(history, edits)!;
  assert.deepEqual([...back.edits], [[ger(2), "Bär"]]);
  assert.equal(back.key, ger(1));
  const again = redone(back.history, back.edits)!;
  assert.deepEqual(new Map(again.edits), edits);
  const first = undone(back.history, back.edits)!;
  assert.equal(first.edits.size, 0);
  assert.equal(undone(first.history, first.edits), null);
  // A new step after taking back drops what was taken back.
  assert.equal(stepped(back.history, [{ key: ger(1), before: undefined, after: "x" }]).undone.length, 0);
});

test("the files read again keep what was typed, but what the files now hold", () => {
  const edits: Edits = new Map([[ger(2), "Bär"], [ger(1), "Wolf neu"], [keyOf(11, "monsters/9/name"), "Gone"]]);
  const now = sheet();
  now.languages[1]!.texts[1] = "Bär";
  const kept = carried(now, edits);
  assert.deepEqual([...kept.keys()], [ger(1), keyOf(11, "monsters/9/name")]);
  // A text the sheet no longer has is still asked for, so the studio refuses it by name: it is never dropped silently.
  assert.deepEqual(pending(now, kept).map((e) => e.id), ["monsters/1/name", "monsters/9/name"]);
  assert.equal(pendingWords(pending(now, kept)), "2 texts changed here");
  assert.equal(pendingWords([{ entry: 10, id: "a", text: "" }, { entry: 11, id: "a", text: "" }]), "2 texts changed here, in 2 languages");
  assert.equal(pendingWords([]), "Nothing changed here");
});

test("the sheet copies as text for a spreadsheet and comes back the same", () => {
  const s = sheet();
  s.languages[0]!.texts[3] = "An \"owl\"\tof the\nnight";
  const text = sheetText(s, new Map(), [0, 3], [0, 1]);
  assert.equal(text, ["text\trecord\tfield\tUSA\tGER", "monsters/1/name\t1\tname\tWolf\tWolf (de)", "monsters/4/name\t4\tname\t\"An \"\"owl\"\"\tof the\nnight\"\tOwl"].join("\r\n"));
  assert.deepEqual(fields(text)[2], ["monsters/4/name", "4", "name", "An \"owl\"\tof the\nnight", "Owl"]);
  const same = pasted(s, new Map(), text);
  assert.ok(typeof same !== "string");
  assert.deepEqual([same.taken, same.left, same.edits.size], [0, [], 0], "pasted back unchanged it types nothing");
});

test("the row in hand is found by its name in a sheet read again, not by its place", () => {
  const was = sheet();
  const now = sheet();
  const moved = now.cells.splice(0, 1);
  assert.equal(moved.length, 1, "the first row is gone from the files");
  // Row 2 of the old sheet is row 1 of the new one: the same text is in hand.
  assert.equal(placed(was, now, 2), 1);
  assert.equal(now.cells[1]!.id, was.cells[2]!.id);
  // The row that is gone gives the first row; no sheet before gives the first row; no rows give none.
  assert.equal(placed(was, now, 0), 0);
  assert.equal(placed(null, now, null), 0);
  assert.equal(placed(was, { ...now, cells: [] }, 2), null);
});

test("a pasted field keeps the quotes a spreadsheet had no reason to add, and an open quote swallows nothing", () => {
  // As a spreadsheet copies a cell that only has quotes in it: the letters as they are.
  assert.deepEqual(fields('"Hello" world\tx'), [['"Hello" world', "x"]]);
  assert.deepEqual(fields('"Hello"\tx\r\nsay "hi"\t'), [['"Hello"', "x"], ['say "hi"', ""]]);
  // A quote never closed is a letter: the next row is still a row.
  assert.deepEqual(fields('"open\tx\nnext\ty\n'), [['"open', "x"], ["next", "y"]]);
  // A field in quotes for a reason is taken out of them.
  assert.deepEqual(fields('"a\tb"\tc\n"line\nbreak"\n"say ""hi"""'), [["a\tb", "c"], ["line\nbreak"], ['say "hi"']]);
  assert.deepEqual(fields(""), []);
  // Every text comes back from the sheet's own copy as it was, whatever quotes it has.
  const s = sheet();
  const odd = ['"Hello"', '"open', 'a "b" c', '""', 'tab\t"q"', "\"\"\"x"];
  for (const text of odd) {
    s.languages[0]!.texts[0] = text;
    assert.deepEqual(fields(sheetText(s, new Map(), [0], [0]))[1]![3], text, text);
  }
});

test("a paste whose line breaks or fields the clipboard changed types nothing wrong", () => {
  // A line break that only changed its kind on the way is no change of the text.
  assert.equal(brokenAs("a\r\nb", "x\ny"), "a\nb");
  assert.equal(brokenAs("a\nb\r\nc", "x\r\ny"), "a\r\nb\r\nc");
  assert.equal(brokenAs("a\r\nb", "no break"), "a\r\nb", "a text without line breaks says nothing of their kind");
  assert.equal(brokenAs("a\r\nb", "x\ny\r\nz"), "a\r\nb", "nor does one that has both kinds");
  const s = sheet();
  s.languages[1]!.texts[1] = "Zwei\nZeilen";
  const head = "text\trecord\tfield\tUSA\tGER";
  const same = pasted(s, new Map(), [head, 'monsters/2/name\t2\tname\tBear\t"Zwei\r\nZeilen"'].join("\r\n"));
  assert.ok(typeof same !== "string");
  assert.deepEqual([same.taken, same.edits.size], [0, 0], "the same text with the other kind of line break is not typed in");
  const other = pasted(s, new Map(), [head, 'monsters/2/name\t2\tname\tBear\t"Drei\r\nZeilen"'].join("\r\n"));
  assert.ok(typeof other !== "string");
  assert.deepEqual([...other.edits.values()], ["Drei\nZeilen"], "a changed text keeps the line breaks its text has");
  // A cell that begins with a quote and a later one that ends with one run together: the row has not the header's
  // fields any more, and nothing of it is taken.
  const merged = pasted(s, new Map(), [head, 'monsters/1/name\t1\tname\t"Open\tshut"'].join("\n"));
  assert.ok(typeof merged !== "string");
  assert.deepEqual([merged.taken, merged.edits.size], [0, 0]);
  assert.deepEqual(merged.left, ["1 row: not as many fields as the first line, so nothing of it was taken"]);
});

test("a paste types what differs, and says what it leaves out", () => {
  const s = sheet();
  const text = ["text\trecord\tfield\tGER\tKOR", "monsters/2/name\t2\tname\tBär\tx", "monsters/4/name\t4\tname\tEule\tx", "monsters/77/name\t77\tname\tNiemand\tx", "monsters/1/name\t1\tname\tWolf (de)\tx", ""].join("\n");
  const got = pasted(s, new Map(), text);
  assert.ok(typeof got !== "string");
  assert.deepEqual([...got.edits], [[ger(2), "Bär"]]);
  assert.equal(got.taken, 1);
  assert.deepEqual(got.left, ["Column KOR: not a language of this table", "1 row: no text of that name in this table", "1 text: cannot be typed into"]);
  assert.deepEqual(got.steps, [{ key: ger(2), before: undefined, after: "Bär" }]);
  assert.equal(typeof pasted(s, new Map(), "Bär\tWolf"), "string", "text that is no copied sheet is refused whole");
  assert.equal(typeof pasted(s, new Map(), "text\trecord\tKOR\nmonsters/1/name\t1\tx"), "string");
});

test("the sheet asks the studio and never works out bytes or code pages itself; closing with typed texts asks", () => {
  const page = readFileSync(new URL("../../src/features/legacy/TextSheet.tsx", import.meta.url), "utf8");
  for (const command of ["legacy_text_sheet", "legacy_text_sheet_check", "legacy_text_sheet_apply"]) assert.ok(page.includes(`"${command}"`), command);
  assert.ok(page.includes("askConfirm({ title: \"Close the sheet?\""), "texts not in the change list are not lost without a question");
  assert.ok(page.includes("setEdits((cur) => carried(s, cur))"), "reading again keeps what was typed, also what was typed while it read");
  assert.ok(page.includes("setPending(key, TYPED_TEXTS)"), "closing the studio with typed texts asks too");
  const parts = readFileSync(new URL("../../src/features/legacy/TextSheetParts.tsx", import.meta.url), "utf8");
  assert.ok(parts.includes("onDone(was.key, was.before)") && !parts.includes("onDone(l,"), "a step is the text's that was typed into, whatever row is shown when the box is left");
  assert.ok(parts.includes("readOnly={!!locked || busy}"), "nothing is typed while the texts are put in the change list");
  assert.ok(parts.includes("<label key={key}"), "each text has a box of its own: a box's own undo never reaches another text");
  assert.ok(page.includes("pasted(now.sheet, now.edits, text)"), "a paste is typed into the sheet as it is when the clipboard answers");
  const logic = readFileSync(new URL("../../src/lib/legacy/textSheet.ts", import.meta.url), "utf8");
  assert.ok(!/TextEncoder|charCodeAt|codePointAt/.test(logic), "no byte is counted outside the studio");
  const list = readFileSync(new URL("../../src/features/legacy/ClientTables.tsx", import.meta.url), "utf8");
  assert.ok(list.includes('lazy(() => import("./TextSheet"))'), "the sheet loads when it is first opened");
  assert.ok(list.includes("<TextSheet key={`${archiveId}:${texts.table.entry}`}"), "another table is another sheet: no text of one is ever shown or typed under the other's name");
  assert.ok(list.includes("!table.damaged && <IconButton icon={TextCursorInput}"), "every table that reads has the button");
});
