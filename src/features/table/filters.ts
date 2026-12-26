// Filter chips: each chip is one condition of the filter grammar (tables/session.rs:
// parts split at commas outside double quotes, `""` inside quotes is one quote). Pure module: erasable syntax, types only.
import type { CellKind, ColumnView } from "../../lib/api";

type TextOp = "contains" | "not" | "equals" | "startsWith" | "empty" | "notEmpty";
type NumberOp = "eq" | "gt" | "lt" | "between";
/** `in`: the number is one of `5|20..30`; `isNot`: the text is another (both: quick filters only). `quick`: the quick filter and choice that made the chip, as
 *  `filter:choice`; `label`: what the chip says. */
export type Chip = { key: string; op: TextOp | NumberOp | "in" | "isNot"; value: string; value2?: string; label?: string; quick?: string };

const TEXT_OPS: TextOp[] = ["contains", "not", "equals", "startsWith", "empty", "notEmpty"];
const NUMBER_OPS: NumberOp[] = ["eq", "gt", "lt", "between"];

export function opsFor(kind: CellKind): Chip["op"][] {
  if (kind === "integer" || kind === "float") return [...NUMBER_OPS];
  return kind === "list" || kind === "record" || kind === "struct" ? [] : [...TEXT_OPS];
}

export const quote = (value: string): string => `"${value.replaceAll('"', '""')}"`;

/** The mark of the chip that leaves the rows with unsaved changes alone (Direction D v31's "Only items with drafts"):
 *  the filter's own `:edited` part (tables/session.rs `EDITED`), which is no column's. The bars show it by its label. */
export const EDITED = "edited:on";
const EDITED_PART = ":edited";
export const isEdited = (c: Chip): boolean => c.quick === EDITED;
/** The chips with that chip set (`on`) or taken away. The same array when nothing changes. It is of this sitting: a
 *  stored view does not keep it (views.ts), or a table would open on no rows at all. */
export function withEdited(chips: Chip[], on: boolean): Chip[] {
  if (chips.some(isEdited) === on) return chips;
  return on ? [{ key: EDITED_PART, op: "notEmpty", value: "", label: "Edited rows", quick: EDITED }, ...chips] : chips.filter((c) => !isEdited(c));
}

export function chipFilter(c: Chip): string {
  if (isEdited(c)) return EDITED_PART;
  const v = c.value.trim();
  switch (c.op) {
    case "contains": return `${c.key}~${quote(c.value)}`;
    case "not": return `${c.key}!~${quote(c.value)}`;
    case "equals": return `${c.key}=${quote(c.value)}`;
    case "startsWith": return `${c.key}^=${quote(c.value)}`;
    case "empty": return `${c.key}=""`;
    case "notEmpty": return `${c.key}!=""`;
    case "eq": return `${c.key}=${v}`;
    case "gt": return `${c.key}>${v}`;
    case "lt": return `${c.key}<${v}`;
    case "between": return `${c.key}>=${v}, ${c.key}<=${(c.value2 ?? "").trim()}`;
    case "in": return `${c.key}@${v}`;
    case "isNot": return `${c.key}!=${quote(c.value)}`;
  }
}

/** The column a chip's key starts at: `jobs[2]` and `levels[0].type_show` are inside `jobs` and `levels`. */
export const chipColumn = (c: Chip): string => keyColumn(c.key);
const keyColumn = (key: string): string => (key.split(/[[.]/, 1)[0] as string).toLowerCase();

const isNumber = (s: string | undefined) => s !== undefined && s.trim() !== "" && Number.isFinite(Number(s));

export function chipError(c: Chip): string | null {
  if ((NUMBER_OPS as string[]).includes(c.op)) {
    if (!isNumber(c.value) || (c.op === "between" && !isNumber(c.value2))) return `${c.key} needs a number`;
    if (c.op === "between" && Number(c.value) > Number(c.value2)) return `${c.key}: the first number is above the second`;
    return null;
  }
  return c.op !== "in" && c.op !== "empty" && c.op !== "notEmpty" && c.value === "" ? `${c.key} needs some text` : null;
}

export function chipLabel(c: Chip): string {
  if (c.label) return c.label;
  const t = `“${c.value}”`;
  switch (c.op) {
    case "contains": return `${c.key} contains ${t}`;
    case "not": return `${c.key} does not contain ${t}`;
    case "equals": return `${c.key} is ${t}`;
    case "startsWith": return `${c.key} starts with ${t}`;
    case "empty": return `${c.key} is empty`;
    case "notEmpty": return `${c.key} is not empty`;
    case "eq": return `${c.key} = ${c.value.trim()}`;
    case "gt": return `${c.key} > ${c.value.trim()}`;
    case "lt": return `${c.key} < ${c.value.trim()}`;
    case "between": return `${c.key} ${c.value.trim()} – ${(c.value2 ?? "").trim()}`;
    case "in": return `${c.key} is one of ${c.value}`;
    case "isNot": return `${c.key} is not ${t}`;
  }
}

/** The typed expression and every chip, as one filter. `keys`: the list's columns (null: not known yet, keep all chips). */
export function combineFilter(expression: string, chips: Chip[], keys: string[] | null): string {
  const known = keys && new Set(keys.map((k) => k.toLowerCase()));
  const sent = chips.filter((c) => !known || isEdited(c) || known.has(chipColumn(c))).map(chipFilter);
  // A quote typed and not closed yet runs to the end of the text: closed here, it means the same and does not take
  // the chips into it (they would stop being conditions, and the list would show rows they rule out).
  const typed = expression.trim();
  const open = sent.length > 0 && (typed.split('"').length - 1) % 2 === 1;
  return [open ? `${typed}"` : typed, ...sent].filter(Boolean).join(", ");
}

const OPERATORS = ["!~", "<=", ">=", "!=", "^=", "~", "=", "<", ">", "@"];
/** Up to the next comma, `||` or `&&` outside double quotes, and that sign. */
const partOf = (text: string) => (/^(?:"[^"]*(?:"|$)|(?!\|\||&&)[^",])*(?:,|\|\||&&)?/.exec(text) as RegExpExecArray)[0];
/** What may stand before a condition: spaces, opening brackets, and a `!` before a bracket (`!(level>5)`). */
const leadOf = (text: string) => (/^(?:\s|\(|!(?=\s*\())*/.exec(text) as RegExpExecArray)[0];

/** A shown name written as its key: where it is in the text typed and in the text sent. */
interface Renamed { typed: number; typedLength: number; sent: number; sentLength: number }

/** A typed expression with the names the grid shows over its columns written as their keys, for the filter grammar
 *  (`tables/session.rs` `Filter::parse`, `session/expr.rs`), and what was renamed. A real key wins over a shown name,
 *  and a name over several columns stays as typed: it could mean a hidden one. */
function keyed(expression: string, columns: ColumnView[]): { text: string; renamed: Renamed[] } {
  const keys = new Set(columns.map((c) => c.key.toLowerCase()));
  const onKey = (part: string) => OPERATORS.some((op) => part.includes(op) && keys.has(keyColumn(part.slice(0, part.indexOf(op)).trim())));
  const titles = columns.flatMap((c): [string, string][] => (c.title ? [[c.title, c.key]] : []));
  // The longest first: a name may have a comma in it ("Damage, HP").
  const names = [...titles, ...columns.flatMap((c) => c.inside ?? [])].sort((a, b) => b[0].length - a[0].length);
  const renamed: Renamed[] = [];
  let out = "";
  for (let rest = expression; rest; ) {
    const typed = rest.slice(leadOf(rest).length);
    const starts = ([name]: [string, string]) => {
      const after = typed.slice(name.length).trimStart();
      return typed.slice(0, name.length).toLowerCase() === name.toLowerCase() && OPERATORS.some((op) => after.startsWith(op)) && !keys.has((name.split(",").at(-1) as string).trim().toLowerCase());
    };
    const shown = onKey(partOf(typed)) ? undefined : names.find(starts);
    out += rest.slice(0, rest.length - typed.length);
    rest = typed;
    if (shown) {
      const once = names.filter(([name]) => name.toLowerCase() === shown[0].toLowerCase()).length === 1;
      if (once) renamed.push({ typed: expression.length - rest.length, typedLength: shown[0].length, sent: out.length, sentLength: shown[1].length });
      out += once ? shown[1] : typed.slice(0, shown[0].length);
      rest = typed.slice(shown[0].length);
    }
    const part = partOf(rest);
    out += part;
    rest = rest.slice(part.length);
  }
  return { text: out, renamed };
}

export const withKeys = (expression: string, columns: ColumnView[]): string => keyed(expression, columns).text;

/** A place of the filter the list did not understand, as the list counts the text it was sent (`GridView.filterProblems`). */
export interface FilterProblem { from: number; to: number; message: string }

/** `problem` as a place in the text typed: the text cut before, at and after it. The list reads the names typed as keys
 *  and the text without the spaces around it, so its places are not the box's. Nothing is marked (`at` empty) when the
 *  place is in a filter chip, or not in this text any more (it was typed over since). */
export function typedProblem(problem: FilterProblem, typed: string, columns: ColumnView[]): { before: string; at: string; after: string; message: string } {
  const { text, renamed } = keyed(typed, columns);
  const lead = text.length - text.trimStart().length;
  /** A place in the text sent, in the text typed; a place inside a key is the start or the end of its name. */
  const back = (sent: number, end: boolean): number => {
    let moved = 0;
    for (const r of renamed) {
      if (sent <= r.sent && !(end && sent === r.sent + r.sentLength)) break;
      if (sent < r.sent + r.sentLength || (end && sent === r.sent + r.sentLength)) return r.typed + (end ? r.typedLength : 0);
      moved += r.typedLength - r.sentLength;
    }
    return sent + moved;
  };
  const [from, to] = [back(problem.from + lead, false), back(problem.to + lead, true)];
  const inside = problem.to + lead <= text.trimEnd().length && from < to && to <= typed.length;
  return inside ? { before: typed.slice(0, from), at: typed.slice(from, to), after: typed.slice(to), message: problem.message } : { before: typed, at: "", after: "", message: problem.message };
}

/** `text` cut into runs, the case-insensitive matches of any word marked as hits. */
export function highlight(text: string, words: string[]): { text: string; hit: boolean }[] {
  const ws = words.filter(Boolean).sort((a, b) => b.length - a.length);
  if (!ws.length || !text) return [{ text, hit: false }];
  const re = new RegExp(ws.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|"), "gi");
  const out: { text: string; hit: boolean }[] = [];
  let at = 0;
  for (const m of text.matchAll(re)) {
    if (m.index > at) out.push({ text: text.slice(at, m.index), hit: false });
    out.push({ text: m[0], hit: true });
    at = m.index + m[0].length;
  }
  if (at < text.length) out.push({ text: text.slice(at), hit: false });
  return out.length ? out : [{ text, hit: false }];
}
