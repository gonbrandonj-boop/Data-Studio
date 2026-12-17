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

export function chipFilter(c: Chip): string {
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
  return [expression.trim(), ...chips.filter((c) => !known || known.has(chipColumn(c))).map(chipFilter)].filter(Boolean).join(", ");
}

const OPERATORS = ["!~", "<=", ">=", "!=", "^=", "~", "=", "<", ">", "@"];
/** Up to the next comma or `||` outside double quotes, and that sign. */
const partOf = (text: string) => (/^(?:"[^"]*(?:"|$)|(?!\|\|)[^",])*(?:,|\|\|)?/.exec(text) as RegExpExecArray)[0];

/** A typed expression with the names the grid shows over its columns written as their keys, for the filter grammar. A
 *  real key wins over a shown name, and a name over several columns stays as typed: it could mean a hidden one. */
export function withKeys(expression: string, columns: ColumnView[]): string {
  const keys = new Set(columns.map((c) => c.key.toLowerCase()));
  const onKey = (part: string) => OPERATORS.some((op) => part.includes(op) && keys.has(keyColumn(part.slice(0, part.indexOf(op)).trim())));
  const titles = columns.flatMap((c): [string, string][] => (c.title ? [[c.title, c.key]] : []));
  // The longest first: a name may have a comma in it ("Damage, HP").
  const names = [...titles, ...columns.flatMap((c) => c.inside ?? [])].sort((a, b) => b[0].length - a[0].length);
  let out = "";
  for (let rest = expression; rest; ) {
    const typed = rest.trimStart();
    const starts = ([name]: [string, string]) => {
      const after = typed.slice(name.length).trimStart();
      return typed.slice(0, name.length).toLowerCase() === name.toLowerCase() && OPERATORS.some((op) => after.startsWith(op)) && !keys.has((name.split(",").at(-1) as string).trim().toLowerCase());
    };
    const shown = onKey(partOf(rest)) ? undefined : names.find(starts);
    if (shown) {
      const once = names.filter(([name]) => name.toLowerCase() === shown[0].toLowerCase()).length === 1;
      out += rest.slice(0, rest.length - typed.length) + (once ? shown[1] : typed.slice(0, shown[0].length));
      rest = typed.slice(shown[0].length);
    }
    const part = partOf(rest);
    out += part;
    rest = rest.slice(part.length);
  }
  return out;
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
