// A client's Excel-style XML config table (features/legacy/workbook.ts): read as the game's reader takes it (the
// client of 2026: 0x140107E80 a sheet by its place and its two counts, 0x1401076C0 the rows in order, a cell's
// ss:Index, the text of its Data, row 2 as the names), and changed by splices that leave the rest of the text alone.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { addRow, columnName, copiedCell, decoded, letters, pastedCells, readBook, recordsWith, removeRow, setCell, setCells, spliced, type Book, type Changed } from "../../src/features/legacy/workbook.ts";

const HEAD = `<?xml version="1.0"?>\r\n<?mso-application progid="Excel.Sheet"?>\r\n<Workbook xmlns="urn:schemas-microsoft-com:office:spreadsheet"\r\n xmlns:x="urn:schemas-microsoft-com:office:excel"\r\n xmlns:ss="urn:schemas-microsoft-com:office:spreadsheet">\r\n <Styles>\r\n  <Style ss:ID="s62"/>\r\n </Styles>\r\n`;
const sheet = (name: string, columns: number, rows: number, body: string) =>
  ` <Worksheet ss:Name="${name}">\r\n  <Table ss:ExpandedColumnCount="${columns}" ss:ExpandedRowCount="${rows}" x:FullColumns="1">\r\n   <Column ss:Width="54"/>\r\n${body}  </Table>\r\n  <WorksheetOptions xmlns="urn:schemas-microsoft-com:office:excel"/>\r\n </Worksheet>\r\n`;
const ROWS =
  `   <Row ss:Height="20">\r\n    <Cell ss:MergeAcross="2" ss:StyleID="s62"><Data ss:Type="String">Heal skills &amp; names</Data></Cell>\r\n   </Row>\r\n` +
  `   <Row>\r\n    <Cell><Data ss:Type="String">Skill ID</Data></Cell>\r\n    <Cell><Data ss:Type="String">NAME</Data></Cell>\r\n    <Cell ss:Index="4"><Data ss:Type="String">Note</Data></Cell>\r\n   </Row>\r\n` +
  `   <Row ss:AutoFitHeight="0">\r\n    <Cell><Data ss:Type="Number">785</Data></Cell>\r\n    <Cell><Data ss:Type="String">Heal &lt;1&gt;</Data><Comment><Data>not this</Data></Comment></Cell>\r\n   </Row>\r\n` +
  `   <Row ss:AutoFitHeight="0">\r\n    <Cell ss:StyleID="s62"/>\r\n    <Cell ss:Index="3" ss:Formula="=INT(38.9)"><Data ss:Type="Number">38</Data></Cell>\r\n    <Cell><ss:Data ss:Type="String" xmlns="http://www.w3.org/TR/REC-html40"><B>bold</B> text</ss:Data></Cell>\r\n    <Cell><Data ss:Type="String">past the columns</Data></Cell>\r\n   </Row>\r\n` +
  `   <Row ss:AutoFitHeight="0"/>\r\n`;
const BOOK = HEAD + sheet("Sheet1", 4, 9, ROWS) + sheet("Sheet2", 1, 1, `   <Row/>\r\n`) + `</Workbook>\r\n`;

const book = (text: string): Book => {
  const b = readBook(text);
  assert.ok(!("not" in b), "not" in b ? b.not : "");
  return b;
};
const text = (c: Changed): string => {
  assert.ok(!("refused" in c), "refused" in c ? c.refused : "");
  return c.text;
};
const refused = (c: Changed): string => {
  assert.ok("refused" in c, "it was not refused");
  return c.refused;
};
const cells = (b: Book, place = 1) => b.sheets[place - 1]!.rows.map((r) => r.map((c) => (c === null ? null : c.kind === "value" ? c.text : `(${c.kind})`)));
/** `after` is `before` with only `was` replaced by `now`, once. */
const only = (before: string, after: string, was: string, now: string) => {
  assert.equal(before.split(was).length, 2, `the fixture has ${JSON.stringify(was)} once`);
  assert.equal(after, before.replace(was, now));
};

test("a workbook reads as the game's reader takes it", () => {
  const b = book(BOOK);
  assert.equal(b.unread, null);
  assert.deepEqual(b.sheets.map((s) => [s.place, s.name, s.columns.length, s.declared, s.rows.length, s.problem]), [[1, "Sheet1", 4, 9, 5, null], [2, "Sheet2", 1, 1, 1, null]]);
  // A cell's ss:Index moves it right; a merged heading does not (the game does not read ss:MergeAcross); a cell past
  // the sheet's columns is not read; a comment's own Data is no value; ss:Data is none either.
  assert.deepEqual(cells(b), [
    ["Heal skills & names", null, null, null],
    ["Skill ID", "NAME", null, "Note"],
    ["785", "Heal <1>", null, null],
    ["(none)", null, "38", "(other)"],
    [null, null, null, null],
  ]);
  assert.equal(b.sheets[0]!.rows[3]![2]!.formula, "=INT(38.9)");
  assert.equal(b.sheets[0]!.rows[3]![3]!.text, "bold text");
  // Row 2 names the columns: spaces dropped, small letters, and none from the first column without a name on.
  assert.deepEqual(b.sheets[0]!.columns.map((c) => [c.label, c.name, c.heading]), [["Skill ID", "skillid", "Heal skills & names"], ["NAME", "name", ""], ["", null, ""], ["Note", null, ""]]);
  assert.equal(columnName("Text Color_R"), "textcolor_r");
  assert.deepEqual(recordsWith(b.sheets[0]!, ""), [2, 3, 4]);
  assert.deepEqual(recordsWith(b.sheets[0]!, " heal "), [2], "the heading's own words find no record");
  assert.deepEqual([letters(1), letters(26), letters(27), letters(194)], ["A", "Z", "AA", "GL"]);
});

test("what is no such table says why, and what the game would not read is said", () => {
  const not = (t: string) => {
    const b = readBook(t);
    assert.ok("not" in b);
    return b.not;
  };
  assert.match(not(`<CONTENTS><MAP ID="0"/></CONTENTS>`), /its root is not Workbook/);
  assert.match(not(`<Workbook><Worksheet></Workbook>`), /line 1: <\/Workbook> closes nothing that is open/);
  assert.match(not(`<Workbook>\n<Worksheet ss:Name="a>\n</Workbook>`), /line 2: a tag is not written as XML/);
  assert.match(not(`<Workbook><!-- never closed </Workbook>`), /a comment is not closed/);
  assert.match(not(`<Workbook>`), /<Workbook> is not closed/);
  assert.match(not(`<!DOCTYPE x><Workbook/>`), /a declaration/);
  assert.match(book(BOOK.replace("urn:schemas-microsoft-com:office:excel\"\r\n xmlns:ss", "urn:other\"\r\n xmlns:ss")).unread ?? "", /reads no cell of this file/);
  const noCount = book(BOOK.replace(` ss:ExpandedRowCount="9"`, ""));
  assert.match(noCount.sheets[0]!.problem ?? "", /does not say how many rows and columns/);
  assert.match(refused(setCell(BOOK.replace(` ss:ExpandedRowCount="9"`, ""), 1, 3, 1, "1")), /does not say how many/);
  // More rows than the sheet says: the game reads the first of them only, and nothing is changed here.
  const short = BOOK.replace(`ss:ExpandedRowCount="9"`, `ss:ExpandedRowCount="3"`);
  assert.equal(book(short).sheets[0]!.rows.length, 3);
  assert.match(refused(setCell(short, 1, 3, 1, "1")), /has 5 rows but says it has 3/);
  const back = BOOK.replace(`<Cell ss:Index="3" ss:Formula`, `<Cell ss:Index="1" ss:Formula`);
  assert.match(refused(setCell(back, 1, 3, 1, "1")), /Row 4: a cell's ss:Index is no column to the right/);
  assert.equal(decoded("a&#10;b&#x41;&amp;&unknown;&#0;"), "a\nbA&&unknown;&#0;");
});

test("a value typed over a cell's value changes that text and nothing else", () => {
  const typed = text(setCell(BOOK, 1, 3, 2, "Heal & more\r\nline <2>"));
  only(BOOK, typed, "Heal &lt;1&gt;</Data><Comment>", "Heal &amp; more&#10;line &lt;2&gt;</Data><Comment>");
  assert.equal(book(typed).sheets[0]!.rows[2]![1]!.text, "Heal & more\nline <2>");
  // A number stays a number; a word in a number's cell makes it a String, which Excel still opens.
  only(BOOK, text(setCell(BOOK, 1, 3, 1, "-12.5")), `<Data ss:Type="Number">785</Data>`, `<Data ss:Type="Number">-12.5</Data>`);
  only(BOOK, text(setCell(BOOK, 1, 3, 1, "none")), `<Data ss:Type="Number">785</Data>`, `<Data ss:Type="String">none</Data>`);
  only(BOOK, text(setCell(BOOK, 1, 3, 1, "")), `<Data ss:Type="Number">785</Data>`, `<Data ss:Type="String"></Data>`);
  only(BOOK, text(setCell(BOOK, 1, 3, 2, "42")), "Heal &lt;1&gt;</Data><Comment>", "42</Data><Comment>");
  // The same value again, and nothing into no cell, change nothing.
  assert.deepEqual(setCell(BOOK, 1, 3, 1, "785"), { text: BOOK, back: [] });
  assert.deepEqual(setCell(BOOK, 1, 5, 2, ""), { text: BOOK, back: [] });
  assert.deepEqual(setCell(BOOK, 1, 4, 1, ""), { text: BOOK, back: [] });
  // A value over a formula takes the formula's place, as in Excel.
  only(BOOK, text(setCell(BOOK, 1, 4, 3, "40")), `<Cell ss:Index="3" ss:Formula="=INT(38.9)"><Data ss:Type="Number">38</Data>`, `<Cell ss:Index="3"><Data ss:Type="Number">40</Data>`);
});

test("a value typed where no value stands makes the cell, in its column", () => {
  // A cell without Data.
  only(BOOK, text(setCell(BOOK, 1, 4, 1, "7")), `<Cell ss:StyleID="s62"/>\r\n    <Cell ss:Index="3"`, `<Cell ss:StyleID="s62"><Data ss:Type="Number">7</Data></Cell>\r\n    <Cell ss:Index="3"`);
  const held = BOOK.replace(`<Cell ss:StyleID="s62"/>\r\n    <Cell ss:Index="3"`, `<Cell ss:StyleID="s62"><Comment/></Cell>\r\n    <Cell ss:Index="3"`);
  only(held, text(setCell(held, 1, 4, 1, "x")), `<Cell ss:StyleID="s62"><Comment/>`, `<Cell ss:StyleID="s62"><Data ss:Type="String">x</Data><Comment/>`);
  const empty = BOOK.replace(`<Data ss:Type="Number">785</Data>`, `<Data ss:Type="Number"/>`);
  only(empty, text(setCell(empty, 1, 3, 1, "9")), `<Data ss:Type="Number"/>`, `<Data ss:Type="Number">9</Data>`);
  // After the row's last cell: the next column needs no ss:Index, a later one does.
  only(BOOK, text(setCell(BOOK, 1, 3, 3, "a")), `</Comment></Cell>\r\n`, `</Comment></Cell>\r\n    <Cell><Data ss:Type="String">a</Data></Cell>\r\n`);
  only(BOOK, text(setCell(BOOK, 1, 3, 4, "a")), `</Comment></Cell>\r\n`, `</Comment></Cell>\r\n    <Cell ss:Index="4"><Data ss:Type="String">a</Data></Cell>\r\n`);
  // In a gap: the cell after it keeps the place it names.
  const gap = text(setCell(BOOK, 1, 4, 2, "b"));
  only(BOOK, gap, `<Cell ss:StyleID="s62"/>\r\n`, `<Cell ss:StyleID="s62"/>\r\n    <Cell><Data ss:Type="String">b</Data></Cell>\r\n`);
  assert.deepEqual(cells(book(gap))[3], ["(none)", "b", "38", "(other)"]);
  // In a row of no cells, closed by its own tag or not.
  only(BOOK, text(setCell(BOOK, 1, 5, 2, "c")), `   <Row ss:AutoFitHeight="0"/>\r\n`, `   <Row ss:AutoFitHeight="0">\r\n    <Cell ss:Index="2"><Data ss:Type="String">c</Data></Cell>\r\n   </Row>\r\n`);
  const open = BOOK.replace(`   <Row ss:AutoFitHeight="0"/>\r\n`, `   <Row ss:AutoFitHeight="0"></Row>\r\n`);
  only(open, text(setCell(open, 1, 5, 1, "c")), `<Row ss:AutoFitHeight="0"></Row>`, `<Row ss:AutoFitHeight="0">\r\n    <Cell><Data ss:Type="String">c</Data></Cell></Row>`);
});

test("what cannot be changed here is refused and changes nothing", () => {
  assert.match(refused(setCell(BOOK, 1, 1, 1, "x")), /Rows 1 and 2 are the sheet's heading/);
  assert.match(refused(setCell(BOOK, 1, 2, 1, "x")), /Rows 1 and 2/);
  assert.match(refused(setCell(BOOK, 1, 4, 4, "x")), /formatted text, which the game reads no value from/);
  assert.match(refused(setCell(BOOK, 1, 6, 1, "x")), /reads no row 6, column 1/);
  assert.match(refused(setCell(BOOK, 1, 3, 5, "x")), /reads no row 3, column 5/);
  assert.match(refused(setCell(BOOK, 3, 3, 1, "x")), /no sheet 3/);
  assert.match(refused(setCell(BOOK, 1, 3, 1, "a\u0001b")), /cannot hold/);
  const merged = BOOK.replace(`<Cell><Data ss:Type="Number">785</Data></Cell>`, `<Cell ss:MergeAcross="1"><Data ss:Type="Number">785</Data></Cell>`);
  assert.match(refused(setCell(merged, 1, 3, 4, "x")), /merged cells/);
  assert.equal(book(text(setCell(merged, 1, 3, 1, "786"))).sheets[0]!.rows[2]![0]!.text, "786", "a value that stands in such a row is still changed");
  assert.match(refused(setCell("<a/>", 1, 3, 1, "x")), /root is not Workbook/);
  assert.match(refused(setCell(BOOK, 1, 3, 1, "half \ud83d of a pair")), /cannot hold/);
  assert.equal(book(text(setCell(BOOK, 1, 3, 1, "whole \ud83d\ude00 pair"))).sheets[0]!.rows[2]![0]!.text, "whole \ud83d\ude00 pair");
  // Under a cell merged downwards no new cell is made: where it would stand is not sure. A value that stands is changed.
  const down = BOOK.replace(`<Cell ss:StyleID="s62"/>`, `<Cell ss:StyleID="s62" ss:MergeDown="1"/>`);
  assert.match(refused(setCell(down, 1, 5, 1, "x")), /merged downwards, so where a new cell stands here is not sure/);
  assert.equal(book(text(setCell(down, 1, 3, 1, "1"))).sheets[0]!.rows[2]![0]!.text, "1");
});

test("a block of values goes in whole or not at all, and is taken back as one", () => {
  const values = [{ row: 3, col: 1, value: "786" }, { row: 3, col: 3, value: "new" }, { row: 4, col: 1, value: "1\r\n2" }, { row: 5, col: 4, value: "last" }, { row: 3, col: 2, value: "Heal <1>" }];
  const made = setCells(BOOK, 1, values);
  assert.ok(!("refused" in made));
  assert.deepEqual(cells(book(made.text)).slice(2), [["786", "Heal <1>", "new", null], ["1\n2", null, "38", "(other)"], [null, null, null, "last"]]);
  assert.equal(spliced(made.text, made.back).text, BOOK);
  // The same cell twice: the last value stands.
  assert.equal(book(text(setCells(BOOK, 1, [{ row: 3, col: 1, value: "1" }, { row: 3, col: 1, value: "2" }]))).sheets[0]!.rows[2]![0]!.text, "2");
  // One refused cell refuses them all, and says which.
  assert.match(refused(setCells(BOOK, 1, [{ row: 3, col: 1, value: "786" }, { row: 4, col: 4, value: "x" }])), /^Row 4, column D: This cell holds formatted text.* Nothing was changed$/);
  assert.deepEqual(setCells(BOOK, 1, []), { text: BOOK, back: [] });
  assert.deepEqual(setCells(BOOK, 1, [{ row: 3, col: 1, value: "785" }, { row: 5, col: 1, value: "" }]), { text: BOOK, back: [] });
});

test("new cells of one row go in together, each in its column, and a value is a number only as a sheet program keeps it", () => {
  // An empty row written as one tag gets all its cells at once; a cell that does not follow the one before names its column.
  const empty = text(setCells(BOOK, 1, [{ row: 5, col: 4, value: "d" }, { row: 5, col: 1, value: "1" }, { row: 5, col: 2, value: "b" }]));
  only(BOOK, empty, `   <Row ss:AutoFitHeight="0"/>\r\n`, `   <Row ss:AutoFitHeight="0">\r\n    <Cell><Data ss:Type="Number">1</Data></Cell>\r\n    <Cell><Data ss:Type="String">b</Data></Cell>\r\n    <Cell ss:Index="4"><Data ss:Type="String">d</Data></Cell>\r\n   </Row>\r\n`);
  assert.deepEqual(cells(book(empty))[4], ["1", "b", null, "d"]);
  // Two new cells after the same standing cell, and one that stands, in one change.
  const after = text(setCells(BOOK, 1, [{ row: 3, col: 4, value: "n" }, { row: 3, col: 3, value: "x" }, { row: 3, col: 1, value: "786" }]));
  assert.deepEqual(cells(book(after))[2], ["786", "Heal <1>", "x", "n"]);
  assert.match(after, /<\/Comment><\/Cell>\r\n {4}<Cell><Data ss:Type="String">x<\/Data><\/Cell>\r\n {4}<Cell><Data ss:Type="String">n<\/Data><\/Cell>\r\n {3}<\/Row>/);
  // A new cell between two that stand: the one after it names its column already.
  assert.deepEqual(cells(book(text(setCell(BOOK, 1, 4, 2, "mid"))))[3], ["(none)", "mid", "38", "(other)"]);
  // Many cells: the whole sheet's records, each a value of its own.
  const wide = HEAD + sheet("S", 30, 402, `   <Row/>\r\n   <Row/>\r\n` + Array.from({ length: 400 }, (_, r) => `   <Row>\r\n${Array.from({ length: r % 2 ? 30 : 3 }, () => `    <Cell><Data ss:Type="Number">0</Data></Cell>\r\n`).join("")}   </Row>\r\n`).join("")) + `</Workbook>\r\n`;
  const values = Array.from({ length: 400 * 30 }, (_, i) => ({ row: 3 + Math.floor(i / 30), col: 1 + (i % 30), value: `${i}` }));
  const filled = setCells(wide, 1, values);
  assert.deepEqual(cells(book(text(filled))).slice(2).flat(), values.map((v) => v.value));
  assert.equal(spliced(text(filled), "refused" in filled ? [] : filled.back).text, wide);
  // What a sheet program would not give back as typed is written as text.
  const typeOf = (value: string) => /<Data ss:Type="(\w+)">[^<]*<\/Data><\/Cell>\r\n {3}<\/Row>\r\n {2}<\/Table>\r\n {2}<WorksheetOptions[^]*Sheet2/.exec(text(setCell(BOOK, 1, 5, 1, value)))?.[1];
  for (const n of ["0", "7", "-12", "3.25", "-0.5", "123456789012345"]) assert.equal(typeOf(n), "Number", n);
  for (const t of ["007", "1e5", "1.", ".5", "+3", "1234567890123456", "0x10", "1 000", "NaN", "Infinity", "-"]) assert.equal(typeOf(t), "String", t);
});

test("the clipboard's rows of cells are read as a sheet program writes them, and a cell is written so", () => {
  assert.deepEqual(pastedCells("a\tb\r\nc\td\r\n"), [["a", "b"], ["c", "d"]]);
  assert.deepEqual(pastedCells(""), []);
  assert.deepEqual(pastedCells("\n"), []);
  assert.deepEqual(pastedCells("a\n\nb"), [["a"], [""], ["b"]]);
  assert.deepEqual(pastedCells("\t\n"), [["", ""]]);
  // A cell with a line break, a tab or quotes stands between quotes, its own quotes doubled.
  assert.deepEqual(pastedCells('"two\nlines"\tb\n"a ""word"""\t"tab\there"'), [["two\nlines", "b"], ['a "word"', "tab\there"]]);
  // A quote that closes nothing is the cell's own text.
  assert.deepEqual(pastedCells('"open\tb'), [['"open', "b"]]);
  assert.deepEqual(pastedCells('5" nail\tb'), [['5" nail', "b"]]);
  // A value with quotes of its own and nothing else to quote it for comes as it is.
  assert.deepEqual(pastedCells('"Hello"\t"a" and "b"\n""'), [['"Hello"', '"a" and "b"'], ['""']]);
  for (const cell of ["plain", "two\nlines", "a\tb", 'say "x"', "", '"']) assert.deepEqual(pastedCells(`${copiedCell(cell)}\tnext`), cell === "" ? [["", "next"]] : [[cell, "next"]], JSON.stringify(cell));
});

test("formatted text is shown as its text, and a formula that points at cells keeps the rows where they are", () => {
  const cdata = BOOK.replace(`<B>bold</B> text`, `<B>bold</B> <!-- no --><![CDATA[a>b & <c>]]> &amp; text`);
  assert.equal(book(cdata).sheets[0]!.rows[3]![3]!.text, "bold a>b & <c> & text");
  for (const formula of ["=R[-1]C+1", "=SUM(R3C1:R4C1)", "=RC[-2]*2", "=R3C"]) {
    const points = BOOK.replace(`ss:Formula="=INT(38.9)"`, `ss:Formula="${formula}"`);
    assert.match(refused(addRow(points, 1, 3)), /A formula of this sheet points at other cells/, formula);
    assert.match(refused(removeRow(points, 1, 3)), /points at other cells/, formula);
    assert.equal(book(text(setCell(points, 1, 3, 1, "1"))).sheets[0]!.rows[2]![0]!.text, "1", "its values are still changed");
  }
  for (const formula of ["=INT(38.9)", "=ROUND(1.5,0)", "=&quot;RC&quot;", "=CHAR(67)"]) assert.equal(book(BOOK.replace(`ss:Formula="=INT(38.9)"`, `ss:Formula="${formula}"`)).sheets[0]!.fixed, null, formula);
  // A new row takes its neighbour's height and style, never its place, a span of rows or its being hidden.
  const looks = BOOK.replace(`   <Row ss:AutoFitHeight="0"/>\r\n`, `   <Row ss:Index="7" ss:AutoFitHeight="0" ss:Height="18" ss:Hidden="1" ss:Span="2" ss:StyleID="s62"/>\r\n`);
  assert.match(text(addRow(looks, 1, 5)), /ss:StyleID="s62"\/>\r\n {3}<Row ss:AutoFitHeight="0" ss:Height="18" ss:StyleID="s62"\/>\r\n/);
});

test("a row put in or taken out moves the sheet's count and the place a later row names", () => {
  const indexed = BOOK.replace(`   <Row ss:AutoFitHeight="0"/>\r\n`, `   <Row ss:Index="7" ss:AutoFitHeight="0"/>\r\n`);
  const added = text(addRow(indexed, 1, 3));
  assert.equal(
    added,
    indexed
      .replace(`ss:ExpandedRowCount="9"`, `ss:ExpandedRowCount="10"`)
      .replace(`</Comment></Cell>\r\n   </Row>\r\n`, `</Comment></Cell>\r\n   </Row>\r\n   <Row ss:AutoFitHeight="0"/>\r\n`)
      .replace(`<Row ss:Index="7"`, `<Row ss:Index="8"`),
  );
  assert.deepEqual(cells(book(added)).map((r) => r[0]), ["Heal skills & names", "Skill ID", "785", null, "(none)", null]);
  // After the names: the first record, with a record's height and not the names' row's.
  const first = text(addRow(BOOK, 1, 2));
  only(BOOK.replace(`ss:ExpandedRowCount="9"`, `ss:ExpandedRowCount="10"`), first, `<Cell ss:Index="4"><Data ss:Type="String">Note</Data></Cell>\r\n   </Row>\r\n`, `<Cell ss:Index="4"><Data ss:Type="String">Note</Data></Cell>\r\n   </Row>\r\n   <Row ss:AutoFitHeight="0"/>\r\n`);
  // At the end, and a value in the new row.
  const last = text(addRow(BOOK, 1, 5));
  assert.equal(book(last).sheets[0]!.rows.length, 6);
  assert.deepEqual(cells(book(text(setCell(last, 1, 6, 1, "786"))))[5], ["786", null, null, null]);
  // Taken out, with its line; the second sheet is as it was.
  const taken = text(removeRow(indexed, 1, 4));
  assert.equal(taken.split("\r\n").length, indexed.split("\r\n").length - 6);
  assert.deepEqual(cells(book(taken)).map((r) => r[0]), ["Heal skills & names", "Skill ID", "785", null]);
  assert.match(taken, /ss:ExpandedRowCount="8"/);
  assert.match(taken, /<Row ss:Index="6" ss:AutoFitHeight="0"\/>/);
  assert.deepEqual(book(taken).sheets[1], book(indexed).sheets[1]);
  assert.equal(text(removeRow(text(addRow(BOOK, 1, 3)), 1, 4)), BOOK, "a row put in and taken out again leaves the text as it was");
  // Refused.
  assert.match(refused(addRow(BOOK, 1, 1)), /Rows 1 and 2/);
  assert.match(refused(addRow(BOOK, 1, 6)), /no row 6/);
  assert.match(refused(addRow(BOOK, 2, 2)), /no row 2, which names its columns/);
  assert.match(refused(removeRow(BOOK, 1, 2)), /Rows 1 and 2/);
  assert.match(refused(removeRow(BOOK, 1, 6)), /no row 6/);
  const down = BOOK.replace(`<Cell ss:StyleID="s62"/>`, `<Cell ss:StyleID="s62" ss:MergeDown="1"/>`);
  assert.match(refused(addRow(down, 1, 3)), /merged downwards/);
  assert.match(refused(removeRow(down, 1, 3)), /merged downwards/);
  assert.equal(book(text(setCell(down, 1, 3, 1, "1"))).sheets[0]!.rows[2]![0]!.text, "1", "its values are still changed");
});

test("a change is taken back by the splices it gives", () => {
  let now = BOOK;
  const backs = [];
  for (const change of [(t: string) => setCell(t, 1, 3, 1, "none"), (t: string) => addRow(t, 1, 3), (t: string) => setCell(t, 1, 4, 4, "new"), (t: string) => removeRow(t, 1, 3), (t: string) => setCell(t, 1, 4, 3, "1")]) {
    const c = change(now);
    assert.ok(!("refused" in c), "refused" in c ? c.refused : "");
    backs.push(c.back);
    now = c.text;
  }
  assert.notEqual(now, BOOK);
  for (const back of backs.reverse()) now = spliced(now, back).text;
  assert.equal(now, BOOK);
  const one = spliced("abcdef", [{ from: 4, to: 5, insert: "XY" }, { from: 1, to: 2, insert: "" }]);
  assert.equal(one.text, "acdXYf");
  assert.equal(spliced(one.text, one.back).text, "abcdef");
  assert.throws(() => spliced("abc", [{ from: 0, to: 2, insert: "" }, { from: 1, to: 3, insert: "" }]));
});

test("a text with line feeds alone keeps them, and one written on one line is still changed", () => {
  const lf = BOOK.replace(/\r\n/g, "\n");
  const added = text(addRow(lf, 1, 5));
  assert.ok(!added.includes("\r"));
  only(lf.replace(`ss:ExpandedRowCount="9"`, `ss:ExpandedRowCount="10"`), added, `   <Row ss:AutoFitHeight="0"/>\n`, `   <Row ss:AutoFitHeight="0"/>\n   <Row ss:AutoFitHeight="0"/>\n`);
  const flat = `<Workbook xmlns:x="urn:schemas-microsoft-com:office:excel"><Worksheet ss:Name="S"><Table ss:ExpandedColumnCount="2" ss:ExpandedRowCount="3"><Row/><Row><Cell><Data ss:Type="String">A</Data></Cell></Row><Row><Cell><Data ss:Type="Number">1</Data></Cell></Row></Table></Worksheet></Workbook>`;
  const b = text(setCell(flat, 1, 3, 2, "2"));
  assert.deepEqual(cells(book(b)), [[null, null], ["A", null], ["1", "2"]]);
  assert.equal(text(removeRow(b, 1, 3)), flat.replace(`ss:ExpandedRowCount="3"`, `ss:ExpandedRowCount="2"`).replace(`<Row><Cell><Data ss:Type="Number">1</Data></Cell></Row>`, ""));
});

// The view reaches React and the app's store, so its source is read, not run; the view itself is tried in the app.
test("the table view changes the editor's own text and nothing behind it", () => {
  const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
  const editor = read("src/features/legacy/TextEditor.tsx");
  // The text editor's text is what the view shows and changes: its save, its change list and its read-only rule stay.
  assert.match(editor, /<WorkbookView text=\{text\} readOnly=\{!!file\.readOnly\} onChange=\{setText\} \/>/);
  assert.match(editor, /textLanguage\(f\.name\) === "xml" && !\("not" in readBook\(/, "only a text that reads as such a table opens as one");
  const view = read("src/features/legacy/WorkbookView.tsx");
  assert.ok(!/invoke\(|textApi|api\./.test(view), "the view calls no command: it only gives the changed text back");
  // Every change goes through the one place that keeps it for Undo and refuses all of a block when one cell is refused.
  // but a cell being typed in, which is in the text with every key, as one change from the text before the first.
  const calls = (view.match(/\b(?:setCells?|addRow|removeRow)\(/g) ?? []).length;
  assert.equal((view.match(/\(t(?:: string)?\) => (?:setCells?|addRow|removeRow)\(t, /g) ?? []).length, calls - 1);
  assert.match(view, /const made = setCell\(now\.base, sheet\.place, now\.at\.row \+ 1, now\.at\.col \+ 1, value\);/, "typing writes the cell it began in");
  assert.ok(calls >= 5);
  assert.equal((view.match(/onChange\(/g) ?? []).length, 4, "the text changes in a change, in undo or redo, with a key typed in a cell and when Escape puts it back");
  assert.match(view, /if \("refused" in made\) return toast\("warn", made\.refused\), false;/);
  assert.match(view, /if \(locked\) return;/);
  // A typing is ended before anything else changes the text, so no step is ever made of, or applied to, another text
  // than the one it is of; and the cell typed in stays drawn wherever the grid is scrolled to, so it keeps the keys.
  assert.match(view, /const step = [^\n]+\n\s+end\(false\);/, "undo and redo end the typing first");
  assert.match(view, /const add = \(\) => \{\n\s+end\(false\);/);
  assert.match(view, /const remove = \(\) => \(end\(false\), /);
  assert.equal((view.match(/rangeExtractor: kept(?:Rows|Cols)/g) ?? []).length, 2);
  assert.match(view, /setAt\(cell\);\n\s+show\(cell\);\n\s+showTyping\(/, "a cell typed in is brought into view");
  assert.ok(!/= text;|\(text, /.test(view.slice(view.indexOf("const change = "), view.indexOf("const moved = "))), "changes start from the text this view left last, never from an older drawing's");
});
