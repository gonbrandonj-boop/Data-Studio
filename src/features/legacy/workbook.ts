// A client's Excel-style XML config table (`data\ExcelXml\*.xml`), as the game's own reader takes it, and the changes
// a table view makes in its text. Pure: no React, no Tauri. The text stays the file: a change is a few splices of it,
// and everything else is kept character for character.
//
// What the client of 2026 reads (its reader: 0x140107F70 opens a file, 0x140107E80 takes a sheet, 0x1401076C0 reads
// its cells, 0x140106AC0 gives a number by row and column name):
// - the root `Workbook`, whose `xmlns:x` must be `urn:schemas-microsoft-com:office:excel`, else no cell is read;
// - a sheet by its place among the `Worksheet`s, from 1, and its `Table`;
// - `ss:ExpandedRowCount` rows and `ss:ExpandedColumnCount` columns of it: the `Row`s in the order they stand (a
//   row's own `ss:Index` is not read), each one's `Cell`s in order, a cell's `ss:Index` moving it to the right;
// - a cell's value: the text of its `Data` (an element of another name, as `ss:Data`, is no value to it);
// - row 2 as the columns' names, spaces dropped and capitals not told apart, ending at the first column without one.
// Every file of the client has a heading in row 1, the names in row 2 and its records from row 3, and every caller
// read starts at row 3. How the reader's XML parser treats white space at the ends of a value is not read here.

/** `insert` in place of the characters `from..to`. */
export interface Splice {
  from: number;
  to: number;
  insert: string;
}

type Span = [from: number, to: number];

interface Attr {
  name: string;
  /** As written between its quotes. */
  value: string;
  at: Span;
  /** With the white space before it. */
  whole: Span;
}

interface El {
  name: string;
  attrs: Attr[];
  open: Span;
  /** Its end tag; null when its start tag closes it (`<Cell/>`). */
  close: Span | null;
  kids: El[];
  /** Nothing but text is directly in it: no comment, CDATA or instruction. */
  plain: boolean;
}

export interface BookCell {
  /** "value": the text of its `Data`. "none": a cell without one. "other": formatted text the game reads no value from. */
  kind: "value" | "none" | "other";
  text: string;
  /** Its Excel formula: a value typed over it takes its place, as in Excel. */
  formula: string | null;
}

export interface BookColumn {
  /** Row 2's cell as written, or "" when it has none. */
  label: string;
  /** Row 1's cell: the heading over it. */
  heading: string;
  /** The name the game finds the column by; null from the first column without one on. */
  name: string | null;
  /** An earlier column has the same name. */
  twice: boolean;
}

export interface BookSheet {
  /** Its place among the sheets, from 1: what the game asks for. */
  place: number;
  name: string;
  columns: BookColumn[];
  /** The rows the game reads, row 1 first: each as many cells as the sheet has columns; null where no cell is. */
  rows: (BookCell | null)[][];
  /** `ss:ExpandedRowCount`: the game reads no row past it. */
  declared: number;
  /** Why nothing of the sheet is changed here; null when it is. */
  problem: string | null;
  /** Why no row is added or taken out; null when rows are. */
  fixed: string | null;
}

export interface Book {
  sheets: BookSheet[];
  /** Why the game's reader reads no cell of the file; null when it does. */
  unread: string | null;
}

export type Changed = { text: string; back: Splice[] } | { refused: string };

const EXCEL = "urn:schemas-microsoft-com:office:excel";
/** What is written as a number: one a sheet program gives back as typed. Zeros in front, a bare point and more digits
 *  than such a program keeps are written as text. */
const NUMBER = /^-?(?:0|[1-9]\d{0,14})(?:\.\d{1,15})?$/;
const isNumber = (value: string): boolean => NUMBER.test(value) && value.replace(/[-.]/g, "").length <= 15;
/** What a new row takes of the record beside it. */
const LOOKS = ["ss:AutoFitHeight", "ss:Height", "ss:StyleID"];
const HEADING = "Rows 1 and 2 are the sheet's heading and its columns' names: change them as text";

/** The 1-based line of the character at `at`. */
const lineAt = (text: string, at: number): number => text.slice(0, at).split("\n").length;

const NAMED: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'" };

/** `raw` with its character references read. One that names nothing stays as written. */
export function decoded(raw: string): string {
  return raw.replace(/&(#x[0-9a-fA-F]+|#\d+|\w+);/g, (all, name: string) => {
    if (name[0] !== "#") return NAMED[name] ?? all;
    const code = name[1] === "x" ? parseInt(name.slice(2), 16) : parseInt(name.slice(1), 10);
    return code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code <= 0xdfff) ? String.fromCodePoint(code) : all;
  });
}

/** `value` as an element's text: a line break as Excel writes one. */
const encoded = (value: string): string => value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/\n/g, "&#10;");

function startTag(text: string, at: number): { el: El; next: number } | string {
  const bad = () => `line ${lineAt(text, at)}: a tag is not written as XML`;
  const name = /[^\s/>=<]+/y;
  name.lastIndex = at + 1;
  const n = name.exec(text);
  if (!n) return bad();
  const el: El = { name: n[0], attrs: [], open: [at, at], close: null, kids: [], plain: true };
  let i = name.lastIndex;
  for (;;) {
    const space = i;
    while (/\s/.test(text[i] ?? "")) i++;
    if (text.startsWith("/>", i)) return (el.open = [at, i + 2]), { el, next: i + 2 };
    if (text[i] === ">") return (el.open = [at, i + 1]), (el.close = [i + 1, i + 1]), { el, next: i + 1 };
    const attr = /([^\s/>=<]+)\s*=\s*(?:"([^"<]*)"|'([^'<]*)')/y;
    attr.lastIndex = i;
    const a = attr.exec(text);
    if (!a || i === space) return bad();
    const value = a[2] ?? a[3] ?? "";
    const end = attr.lastIndex;
    el.attrs.push({ name: a[1] ?? "", value, at: [end - 1 - value.length, end - 1], whole: [space, end] });
    i = end;
  }
}

/** The elements of `text`, under a root of no name; or what is wrong with it. An element's `close` is left as an
 *  empty span after its start tag until its end tag is met. */
function scan(text: string): El | string {
  const root: El = { name: "", attrs: [], open: [0, 0], close: null, kids: [], plain: true };
  const stack: El[] = [root];
  let i = 0;
  for (;;) {
    const lt = text.indexOf("<", i);
    if (lt < 0) break;
    const top = stack[stack.length - 1] ?? root;
    const skip = (start: string, end: string, what: string): string | null => {
      const e = text.indexOf(end, lt + start.length);
      if (e < 0) return `line ${lineAt(text, lt)}: ${what} is not closed`;
      top.plain = false;
      i = e + end.length;
      return null;
    };
    if (text.startsWith("<!--", lt) || text.startsWith("<![CDATA[", lt) || text.startsWith("<?", lt)) {
      const wrong = text.startsWith("<!--", lt) ? skip("<!--", "-->", "a comment") : text.startsWith("<?", lt) ? skip("<?", "?>", "an instruction") : skip("<![CDATA[", "]]>", "a CDATA section");
      if (wrong) return wrong;
      continue;
    }
    if (text.startsWith("<!", lt)) return `line ${lineAt(text, lt)}: a declaration (<!…>) is in it`;
    if (text[lt + 1] === "/") {
      const e = text.indexOf(">", lt);
      const name = e < 0 ? "" : text.slice(lt + 2, e).trim();
      if (e < 0 || stack.length < 2 || top.name !== name) return `line ${lineAt(text, lt)}: </${name}> closes nothing that is open`;
      top.close = [lt, e + 1];
      stack.pop();
      i = e + 1;
      continue;
    }
    const tag = startTag(text, lt);
    if (typeof tag === "string") return tag;
    top.kids.push(tag.el);
    if (tag.el.close) stack.push(tag.el);
    i = tag.next;
  }
  const left = stack[stack.length - 1] ?? root;
  return stack.length > 1 ? `line ${lineAt(text, left.open[0])}: <${left.name}> is not closed` : root;
}

const attrOf = (el: El, name: string): Attr | undefined => el.attrs.find((a) => a.name === name);
const kidsOf = (el: El, name: string): El[] => el.kids.filter((k) => k.name === name);
const endOf = (el: El): number => (el.close ? el.close[1] : el.open[1]);
const whole = (value: string | undefined): number | null => (value !== undefined && /^\d+$/.test(value.trim()) ? Number(value.trim()) : null);

interface Placed {
  el: El;
  /** Its column, from 1. */
  col: number;
}

/** A row's cells with the columns the game puts them in; or what is wrong. */
function placed(row: El): Placed[] | string {
  const out: Placed[] = [];
  let col = 0;
  for (const el of kidsOf(row, "Cell")) {
    const index = attrOf(el, "ss:Index");
    const to = index ? whole(index.value) : null;
    if (index && (to === null || to <= col)) return "a cell's ss:Index is no column to the right of the cell before it";
    col = to ?? col + 1;
    out.push({ el, col });
  }
  return out;
}

/** The text in `el` and under it, as written but for its tags. */
function textIn(text: string, el: El): string {
  if (!el.close) return "";
  const kept: string[] = [];
  const raw = text
    .slice(el.open[1], el.close[0])
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, (_, inner: string) => `\u0000${kept.push(inner) - 1}\u0000`)
    .replace(/<[^>]*>/g, "");
  return decoded(raw).replace(/\u0000(\d+)\u0000/g, (_, n: string) => kept[Number(n)] ?? "");
}

function cellOf(text: string, el: El): BookCell {
  const formula = attrOf(el, "ss:Formula")?.value ?? null;
  const data = el.kids.find((k) => k.name === "Data");
  if (data) {
    const simple = data.kids.length === 0 && data.plain;
    const raw = data.close ? text.slice(data.open[1], data.close[0]) : "";
    return simple ? { kind: "value", text: decoded(raw), formula } : { kind: "other", text: textIn(text, data), formula };
  }
  const other = el.kids.find((k) => k.name.endsWith(":Data"));
  return other ? { kind: "other", text: textIn(text, other), formula } : { kind: "none", text: "", formula };
}

interface SheetEls {
  sheet: BookSheet;
  table: El | null;
  /** The `Row`s the game reads. */
  rows: El[];
  /** A cell of it is merged downwards: where a new cell under it stands is not sure. */
  down: boolean;
}

interface Found {
  book: Book;
  sheets: SheetEls[];
}

/** The name the game finds a column by: its row 2 cell without spaces, in small letters. */
export const columnName = (label: string): string => label.replace(/ /g, "").toLowerCase();

function sheetOf(text: string, el: El, place: number): SheetEls {
  const name = decoded(attrOf(el, "ss:Name")?.value ?? "");
  const sheet: BookSheet = { place, name, columns: [], rows: [], declared: 0, problem: null, fixed: null };
  const table = kidsOf(el, "Table")[0] ?? null;
  if (!table) return (sheet.problem = "The sheet has no Table: the game reads nothing of it"), { sheet, table, rows: [], down: false };
  const columns = whole(attrOf(table, "ss:ExpandedColumnCount")?.value);
  const declared = whole(attrOf(table, "ss:ExpandedRowCount")?.value);
  if (columns === null || declared === null) {
    sheet.problem = "The sheet's Table does not say how many rows and columns it has (ss:ExpandedRowCount, ss:ExpandedColumnCount) in whole numbers: the game reads its cells by them";
    return { sheet, table, rows: [], down: false };
  }
  sheet.declared = declared;
  const all = kidsOf(table, "Row");
  const rows = all.slice(0, declared);
  for (const [i, row] of rows.entries()) {
    const cells = placed(row);
    if (typeof cells === "string") {
      sheet.problem ??= `Row ${i + 1}: ${cells}. Put it right as text`;
      sheet.rows.push(Array.from({ length: columns }, () => null));
      continue;
    }
    const line: (BookCell | null)[] = Array.from({ length: columns }, () => null);
    for (const c of cells) if (c.col <= columns) line[c.col - 1] = cellOf(text, c.el);
    sheet.rows.push(line);
  }
  if (all.length > declared) sheet.problem ??= `The sheet has ${all.length} rows but says it has ${declared} (ss:ExpandedRowCount): the game reads no row past that. Put the number right as text`;
  const some = (is: (cell: El) => boolean) => all.some((r) => kidsOf(r, "Cell").some(is));
  const down = some((c) => !!attrOf(c, "ss:MergeDown"));
  if (down) sheet.fixed = "Cells of this sheet are merged downwards (ss:MergeDown), which a row put in or taken out would move: add and remove rows as text, or in Excel";
  // A formula that points at other cells (R1C1, as the file writes them) would point at other rows afterwards.
  else if (some((c) => /(^|[^A-Za-z0-9_"])R(\[-?\d+\]|\d+)?C(\[-?\d+\]|\d+)?(?![A-Za-z0-9_])/.test(decoded(attrOf(c, "ss:Formula")?.value ?? "")))) {
    sheet.fixed = "A formula of this sheet points at other cells, which a row put in or taken out would leave pointing at other rows: add and remove rows as text, or in Excel";
  }
  const seen = new Set<string>();
  let named = true;
  for (let c = 0; c < columns; c++) {
    const label = sheet.rows[1]?.[c]?.text ?? "";
    const name: string | null = named && columnName(label) !== "" ? columnName(label) : null;
    named = name !== null;
    sheet.columns.push({ label, heading: sheet.rows[0]?.[c]?.text ?? "", name, twice: name !== null && seen.has(name) });
    if (name !== null) seen.add(name);
  }
  return { sheet, table, rows, down };
}

function find(text: string): Found | { not: string } {
  const root = scan(text);
  if (typeof root === "string") return { not: `It does not read as XML (${root})` };
  const top = root.kids[0];
  if (!top || root.kids.length !== 1 || top.name !== "Workbook") return { not: "It is no Excel XML workbook: its root is not Workbook" };
  const x = attrOf(top, "xmlns:x")?.value;
  const unread = x === EXCEL ? null : `The game's reader reads no cell of this file: its Workbook's xmlns:x is not ${EXCEL}`;
  const sheets = kidsOf(top, "Worksheet").map((el, i) => sheetOf(text, el, i + 1));
  return { book: { sheets: sheets.map((s) => s.sheet), unread }, sheets };
}

/** `text` as the game's reader takes it; `not`: why it is no such table. */
export function readBook(text: string): Book | { not: string } {
  const found = find(text);
  return "not" in found ? found : found.book;
}

/** `text` after `splices`, none of which overlaps another, and the splices that give `text` back from it. */
export function spliced(text: string, splices: Splice[]): { text: string; back: Splice[] } {
  const order = [...splices].sort((a, b) => a.from - b.from || a.to - b.to);
  const back: Splice[] = [];
  let out = "";
  let at = 0;
  for (const s of order) {
    if (s.from < at || s.to < s.from || s.to > text.length) throw new Error("splices overlap");
    out += text.slice(at, s.from);
    back.push({ from: out.length, to: out.length + s.insert.length, insert: text.slice(s.from, s.to) });
    out += s.insert;
    at = s.to;
  }
  return { text: out + text.slice(at), back };
}

const eolOf = (text: string): string => (text.includes("\r\n") ? "\r\n" : "\n");

/** Where the line of `at` starts, when only white space stands before `at` on it; else null. */
function lineStart(text: string, at: number): number | null {
  const start = text.lastIndexOf("\n", at - 1) + 1;
  return /^[ \t]*$/.test(text.slice(start, at)) ? start : null;
}

const indentOf = (text: string, el: El): string => {
  const start = lineStart(text, el.open[0]);
  return start === null ? "" : text.slice(start, el.open[0]);
};

/** The characters XML 1.0 cannot hold, a reference to them included. */
const UNHELD = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]|[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/;

const sheetAt = (found: Found, place: number): SheetEls | string => {
  const s = found.sheets[place - 1];
  if (!s) return `The file has no sheet ${place}`;
  return s.sheet.problem ?? s;
};

/** The same cells in `a` and `b`, but for what `but` says of a row and column (from 0) of sheet `place`. */
function alike(a: Book, b: Book, place: number, rows: (i: number) => number | null, but: (row: number, col: number) => boolean): boolean {
  if (a.sheets.length !== b.sheets.length || a.unread !== b.unread) return false;
  return a.sheets.every((s, n) => {
    const t = b.sheets[n];
    if (!t) return false;
    if (s.name !== t.name || s.columns.length !== t.columns.length || s.problem !== t.problem || s.fixed !== t.fixed) return false;
    if (s.place !== place) return s.declared === t.declared && JSON.stringify(s.rows) === JSON.stringify(t.rows);
    return s.rows.every((row, i) => {
      const to = rows(i);
      if (to === null) return true;
      const other = t.rows[to];
      return other !== undefined && row.every((cell, c) => but(i, c) || JSON.stringify(cell) === JSON.stringify(other[c]));
    });
  });
}

const WRONG = "The change did not come out as asked, so nothing was changed. Change it as text";

function done(text: string, splices: Splice[], check: (after: Book) => boolean): Changed {
  if (splices.length === 0) return { text, back: [] };
  const out = spliced(text, splices);
  const after = readBook(out.text);
  return "not" in after || !check(after) ? { refused: WRONG } : out;
}

const dataOf = (value: string): string => `<Data ss:Type="${isNumber(value) ? "Number" : "String"}">${encoded(value)}</Data>`;

/** The splices that put `value` into a cell that stands in the text. They touch nothing outside that cell. */
function standing(el: El, value: string): Splice[] {
  const splices: Splice[] = [];
  const formula = attrOf(el, "ss:Formula");
  if (formula) splices.push({ from: formula.whole[0], to: formula.whole[1], insert: "" });
  const held = el.kids.find((k) => k.name === "Data");
  if (!held) return [...splices, el.close ? { from: el.open[1], to: el.open[1], insert: dataOf(value) } : { from: el.open[1] - 2, to: el.open[1], insert: `>${dataOf(value)}</Cell>` }];
  const kind = attrOf(held, "ss:Type");
  if (kind && kind.value !== "String" && !(kind.value === "Number" && isNumber(value))) splices.push({ from: kind.at[0], to: kind.at[1], insert: "String" });
  if (held.close) splices.push({ from: held.open[1], to: held.close[0], insert: encoded(value) });
  else splices.push({ from: held.open[1] - 2, to: held.open[1], insert: `>${encoded(value)}</Data>` });
  return splices;
}

/** The splices that make new cells in a row: each after the cell that stands before it, and those that go to the same
 *  place as one splice, in the columns' order. A cell names its column where it does not follow the one before it. */
function fresh(text: string, rowEl: El, cells: Placed[], values: [col: number, value: string][]): Splice[] {
  const eol = eolOf(text);
  const groups = new Map<Placed | null, [number, string][]>();
  for (const v of [...values].sort((x, y) => x[0] - y[0])) {
    const before = cells.filter((c) => c.col < v[0]).pop() ?? null;
    groups.set(before, [...(groups.get(before) ?? []), v]);
  }
  return [...groups].map(([before, group]) => {
    const pad = before ? indentOf(text, before.el) : `${indentOf(text, rowEl)} `;
    let last = before?.col ?? 0;
    let insert = "";
    for (const [col, value] of group) {
      insert += `${eol}${pad}<Cell${col === last + 1 ? "" : ` ss:Index="${col}"`}>${dataOf(value)}</Cell>`;
      last = col;
    }
    if (before) return { from: endOf(before.el), to: endOf(before.el), insert };
    if (rowEl.close) return { from: rowEl.open[1], to: rowEl.open[1], insert };
    return { from: rowEl.open[1] - 2, to: rowEl.open[1], insert: `>${insert}${eol}${indentOf(text, rowEl)}</Row>` };
  });
}

/** A value for a cell: its row and column from 1, as the game counts them. */
export interface CellValue {
  row: number;
  col: number;
  value: string;
}

/** Each of `values` as the value of its cell of sheet `place`: all of them, or none when one is refused. The last
 *  value given for a cell stands. The file is read once for all of them and once more to see that it came out so. */
export function setCells(text: string, place: number, values: CellValue[]): Changed {
  const found = find(text);
  if ("not" in found) return { refused: found.not };
  const s = sheetAt(found, place);
  if (typeof s === "string") return { refused: s };
  const want = new Map<string, CellValue>();
  for (const v of values) want.set(`${v.row - 1},${v.col - 1}`, { ...v, value: v.value.replace(/\r\n?/g, "\n") });
  const splices: Splice[] = [];
  const news = new Map<number, [number, string][]>();
  const rows = new Map<number, Placed[] | string>();
  const unsure = (how: string) => `${how}, so where a new cell stands here is not sure: put the value in as text, or in Excel`;
  const no = (v: CellValue): string | null => {
    if (v.row < 3) return HEADING;
    const rowEl = s.rows[v.row - 1];
    if (!rowEl || v.col < 1 || v.col > s.sheet.columns.length) return `The game reads no row ${v.row}, column ${v.col} of this sheet`;
    if (UNHELD.test(v.value)) return "The value has a character an XML file cannot hold";
    const cells = rows.get(v.row) ?? placed(rowEl);
    rows.set(v.row, cells);
    if (typeof cells === "string") return cells;
    const now = s.sheet.rows[v.row - 1]?.[v.col - 1] ?? null;
    if (now?.kind === "other") return "This cell holds formatted text, which the game reads no value from: change it as text, or in Excel";
    // The value it has already, a formula's result too, is no change: the formula stays.
    if ((now?.kind === "value" ? now.text : null) === v.value || (v.value === "" && (!now || now.kind === "none"))) return null;
    const hit = cells.find((c) => c.col === v.col);
    if (hit) return splices.push(...standing(hit.el, v.value)), null;
    if (cells.some((c) => attrOf(c.el, "ss:MergeAcross"))) return unsure("This row has merged cells");
    if (s.down) return unsure("Cells of this sheet are merged downwards");
    news.set(v.row, [...(news.get(v.row) ?? []), [v.col, v.value]]);
    return null;
  };
  for (const v of want.values()) {
    const refused = no(v);
    if (refused !== null) return { refused: values.length > 1 ? `Row ${v.row}, column ${letters(v.col)}: ${refused}. Nothing was changed` : refused };
  }
  for (const [row, cells] of news) {
    const [rowEl, stand] = [s.rows[row - 1], rows.get(row)];
    if (rowEl && Array.isArray(stand)) splices.push(...fresh(text, rowEl, stand, cells));
  }
  const kept = (cell: BookCell | null | undefined, value: string) => (cell?.kind === "value" && cell.text === value) || (value === "" && (!cell || cell.kind === "none"));
  return done(text, splices, (after) => {
    const to = after.sheets[place - 1];
    if (!to || to.declared !== s.sheet.declared || to.rows.length !== s.sheet.rows.length) return false;
    if (!alike(found.book, after, place, (i) => i, (r, c) => want.has(`${r},${c}`))) return false;
    return [...want.values()].every((v) => kept(to.rows[v.row - 1]?.[v.col - 1], v.value));
  });
}

/** `typed` as the value of the cell of row `row` and column `col` (both from 1, as the game counts them) of sheet `place`. */
export const setCell = (text: string, place: number, row: number, col: number, typed: string): Changed => setCells(text, place, [{ row, col, value: typed }]);

/** What moves the rows after a row put in (`by` 1) or taken out (-1): the sheet's count, and the place a later row names. */
function moved(s: SheetEls, later: El[], by: number): Splice[] | string {
  const count = s.table ? attrOf(s.table, "ss:ExpandedRowCount") : undefined;
  if (!count) return "The sheet does not say how many rows it has";
  const out: Splice[] = [{ from: count.at[0], to: count.at[1], insert: String(s.sheet.declared + by) }];
  for (const row of later) {
    const index = attrOf(row, "ss:Index");
    const at = index ? whole(index.value) : null;
    if (index && at === null) return "A later row's ss:Index is no whole number";
    if (index && at !== null) out.push({ from: index.at[0], to: index.at[1], insert: String(at + by) });
  }
  return out;
}

/** An empty row after row `after` (from 2 on: after the names, or after a record) of sheet `place`. */
export function addRow(text: string, place: number, after: number): Changed {
  const found = find(text);
  if ("not" in found) return { refused: found.not };
  const s = sheetAt(found, place);
  if (typeof s === "string") return { refused: s };
  if (s.sheet.fixed) return { refused: s.sheet.fixed };
  if (s.rows.length < 2) return { refused: "The sheet has no row 2, which names its columns: a record has no place yet" };
  if (after < 2 || after > s.rows.length) return { refused: after < 2 ? HEADING : `The sheet has no row ${after}` };
  const at = s.rows[after - 1];
  if (!at) return { refused: `The sheet has no row ${after}` };
  // Its height and style as the record beside it has them; never the place one names, a span of rows or a hidden one.
  const like = after >= 3 ? at : s.rows[after];
  const attrs = (like?.attrs ?? []).filter((a) => LOOKS.includes(a.name)).map((a) => text.slice(a.whole[0], a.whole[1])).join("");
  const more = moved(s, s.rows.slice(after), 1);
  if (typeof more === "string") return { refused: more };
  const splices = [{ from: endOf(at), to: endOf(at), insert: `${eolOf(text)}${indentOf(text, at)}<Row${attrs}/>` }, ...more];
  const before = found.book;
  return done(text, splices, (now) => {
    const sheet = now.sheets[place - 1];
    const same = alike(before, now, place, (i) => (i < after ? i : i + 1), () => false);
    return same && !!sheet && sheet.declared === s.sheet.declared + 1 && sheet.rows.length === s.sheet.rows.length + 1 && !!sheet.rows[after]?.every((c) => c === null);
  });
}

/** Sheet `place` without its row `row` (a record: from 3 on). */
export function removeRow(text: string, place: number, row: number): Changed {
  const found = find(text);
  if ("not" in found) return { refused: found.not };
  const s = sheetAt(found, place);
  if (typeof s === "string") return { refused: s };
  if (s.sheet.fixed) return { refused: s.sheet.fixed };
  if (row < 3) return { refused: HEADING };
  const el = s.rows[row - 1];
  if (!el) return { refused: `The sheet has no row ${row}` };
  const more = moved(s, s.rows.slice(row), -1);
  if (typeof more === "string") return { refused: more };
  // With its own line, when it has one: the line break before it goes too.
  const start = lineStart(text, el.open[0]);
  const from = start === null || start === 0 ? el.open[0] : start - (text[start - 2] === "\r" ? 2 : 1);
  const before = found.book;
  return done(text, [{ from, to: endOf(el), insert: "" }, ...more], (now) => {
    const sheet = now.sheets[place - 1];
    const same = alike(before, now, place, (i) => (i < row - 1 ? i : i === row - 1 ? null : i - 1), () => false);
    return same && !!sheet && sheet.declared === s.sheet.declared - 1 && sheet.rows.length === s.sheet.rows.length - 1;
  });
}

/** A column's letters in Excel: A for 1, AA for 27. */
export function letters(col: number): string {
  let out = "";
  for (let n = col; n > 0; n = Math.floor((n - 1) / 26)) out = String.fromCharCode(65 + ((n - 1) % 26)) + out;
  return out;
}

/** The rows of `sheet` (their places among its rows, from 0) that are records and hold `find` in a cell, capitals not
 *  told apart; every record for an empty `find`. */
export function recordsWith(sheet: BookSheet, find: string): number[] {
  const want = find.trim().toLowerCase();
  const out: number[] = [];
  for (let i = 2; i < sheet.rows.length; i++) if (want === "" || sheet.rows[i]?.some((c) => c !== null && c.text.toLowerCase().includes(want))) out.push(i);
  return out;
}

/** The rows of cells a sheet program puts on the clipboard: tabs between cells, a line each row, and a cell that holds
 *  a tab or a line break written between quotes, its own quotes doubled. A cell between quotes with none of those
 *  inside is its own text, quotes and all: that is how such a program writes a value that has quotes of its own.
 *  Nothing gives no row. */
export function pastedCells(clip: string): string[][] {
  const text = clip.replace(/\r\n?/g, "\n").replace(/\n$/, "");
  if (text === "") return [];
  const rows: string[][] = [[]];
  let i = 0;
  for (;;) {
    let cell = "";
    if (text[i] === '"') {
      const quoted = /"((?:[^"]|"")*)"(?=\t|\n|$)/y;
      quoted.lastIndex = i;
      const m = quoted.exec(text);
      if (m && /[\t\n]|""/.test(m[1] ?? "")) (cell = (m[1] ?? "").replace(/""/g, '"')), (i = quoted.lastIndex);
    }
    const end = /[\t\n]|$/g;
    end.lastIndex = i;
    const stop = end.exec(text)?.index ?? text.length;
    cell += text.slice(i, stop);
    rows[rows.length - 1]?.push(cell);
    if (stop >= text.length) return rows;
    if (text[stop] === "\n") rows.push([]);
    i = stop + 1;
  }
}

/** A cell's text as a sheet program takes it from the clipboard as one cell. */
export const copiedCell = (text: string): string => (/[\t\n"]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text);
