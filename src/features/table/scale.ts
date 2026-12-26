// "Scale several columns": the rules of the dialog (ScaleDialog.tsx) and its kept recipes. The arithmetic is the
// backend's (session/scale.rs): exact, in whole numbers, so the preview and the change cannot differ. Pure.

import type { ColumnView } from "../../lib/api";

export type Rounding = "nearest" | "down" | "up";

export const ROUNDINGS: { id: Rounding; words: string }[] = [
  { id: "nearest", words: "To the nearest whole number (a half goes away from 0)" },
  { id: "down", words: "Down" },
  { id: "up", words: "Up" },
];

/** A level range that narrows the rows: both ends count. */
export interface Within { column: string; from: number; to: number }

/** What one column would change (session/scale.rs `ColumnScale`). */
export interface ColumnScale { column: string; changes: number; rounded: number; without: number; sample: { row: number; old: string; new: string }[] }
/** What a scale would change (session/scale.rs `ScalePreview`). */
export interface ScalePreview { rows: number; inRange: number; changes: number; columns: ColumnScale[] }

/** The columns a scale may change: numbers that can be edited and do not name another record. */
export const scalable = (columns: ColumnView[]): ColumnView[] => columns.filter((c) => c.editable && (c.kind === "integer" || c.kind === "float") && !c.refers);

/** The percent as the backend takes it ("110", "112.5"), or why it does not: up to 4 decimals, above 0. */
export function percentOf(text: string): { percent: string } | { why: string } {
  const t = text.trim().replace(/%$/, "").trim().replace(",", ".");
  if (t === "") return { why: "Type a percent: 110 makes every value 10 % larger, 50 halves it." };
  if (!/^\d{1,6}(\.\d{1,4})?$/.test(t)) return { why: `"${text.trim()}" is not a percent: digits, with up to 4 decimals (112.5).` };
  if (Number(t) === 0) return { why: "0 % would empty every value: set them with Batch edit (=0) if that is meant." };
  return { percent: t };
}

/** The level range typed, or why it is none; both boxes empty is no range. */
export function withinOf(column: string | null, from: string, to: string): { within: Within | null } | { why: string } {
  if (!column || (from.trim() === "" && to.trim() === "")) return { within: null };
  const whole = (t: string, empty: number) => (t.trim() === "" ? empty : /^\d{1,9}$/.test(t.trim()) ? Number(t.trim()) : null);
  const a = whole(from, 0);
  const b = whole(to, 999_999_999);
  if (a === null || b === null) return { why: "The range takes whole numbers." };
  if (a > b) return { why: `${a} to ${b} holds no row: the first number is the smaller one.` };
  return { within: { column, from: a, to: b } };
}

const count = (n: number, one: string, many: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : many}`;

/** What the backend takes (session/scale.rs `Scale`). */
export interface Scale { columns: string[]; percent: string; rounding: Rounding; within: Within | null }

/** One line for what a scale would change. */
export function scaleLine(p: ScalePreview): string {
  const rows = p.inRange === p.rows ? count(p.rows, "row", "rows") : `${count(p.inRange, "row", "rows")} of ${p.rows.toLocaleString("en-US")} in the range`;
  if (p.changes === 0) return `${rows}: no value would change.`;
  const rounded = p.columns.reduce((n, c) => n + c.rounded, 0);
  return `${rows}: ${count(p.changes, "value changes", "values change")} in ${count(p.columns.filter((c) => c.changes > 0).length, "column", "columns")}${rounded ? `, ${count(rounded, "of them rounded", "of them rounded")}` : ""}. One undo step.`;
}

// ── The monsters of one map ──────────────────────────────────────────────────────

/** One map's monsters as its file was last saved: each monster's number and how many the map holds
 *  (legacy/map_monsters.rs `MapMonsters`). `problem`: why the file was not read; its monsters are not known then. */
export interface MapMonsters { number: number; name: string | null; from: string; monsters: [number, number][]; problem: string | null }

/** A map in the list of maps to narrow by. */
export const mapWords = (m: MapMonsters): string => `${m.number}${m.name ? ` - ${m.name}` : ""} (${m.problem ? "not read" : count(m.monsters.length, "monster", "monsters")})`;

/** Those of `rows` that are a monster of `map`. A monster's number is its row's place in the table counted from
 *  `first`: 0 as the game reads the table, 1 in a list written without the empty monster 0 (the backend proves which:
 *  `scale_first_monster`). */
export function onMap(rows: number[], map: MapMonsters, first: number): number[] {
  const held = new Set(map.monsters.map(([id]) => id));
  return rows.filter((r) => held.has(r + first));
}

/** Why the rows cannot be narrowed to a map when nothing proves which row is which monster. */
export const NO_FIRST = "Nothing proves which row of this table is which monster: it begins with a monster (the game's own lists begin with a row of level 0 and no HP, their monster 0), and no connected database tells. The rows cannot be narrowed to a map.";

/** What narrowing to `map` leaves: `taken` of the selected rows are its monsters, counted from `first` (null: not
 *  counted yet). */
export function mapLine(map: MapMonsters, taken: { rows: number; first: number } | null): string {
  const all = map.monsters.reduce((n, [, each]) => n + each, 0);
  const holds = `Map ${map.number} holds ${count(map.monsters.length, "monster", "different monsters")} (${all.toLocaleString("en-US")} in all), read from ${map.from} as last saved`;
  if (taken === null) return `${holds}.`;
  const rule = taken.first === 0 ? "A monster's number is its row's place in this table, counted from 0." : `This table has no row for monster 0: a monster's number is its row's place counted from ${taken.first}.`;
  return `${holds}. ${taken.rows === 0 ? "None of them is" : `${count(taken.rows, "of them is", "of them are")}`} among the selected rows. ${rule}`;
}

// ── Recipes ──────────────────────────────────────────────────────────────────────────────────────────────────────────

/** A scale kept by name for the lists of one kind (`of`: views.ts `viewKey`). */
export interface Recipe { name: string; of: string; columns: string[]; percent: string; rounding: Rounding; within: Within | null }

export const STORED = "scale-recipes";
const VERSION = 1;
/** So many are kept; one more is refused, so none is dropped unseen. */
export const MOST_RECIPES = 50;
const MOST_COLUMNS = 64;

const isWithin = (w: unknown): w is Within => typeof w === "object" && w !== null && typeof (w as Within).column === "string" && Number.isSafeInteger((w as Within).from) && Number.isSafeInteger((w as Within).to);

const isRecipe = (r: unknown): r is Recipe => {
  if (typeof r !== "object" || r === null) return false;
  const { name, of, columns, percent, rounding, within } = r as Partial<Recipe>;
  return (
    typeof name === "string" && name.length > 0 && name.length <= 80 && typeof of === "string" &&
    Array.isArray(columns) && columns.length > 0 && columns.length <= MOST_COLUMNS && columns.every((c) => typeof c === "string") &&
    typeof percent === "string" && "percent" in percentOf(percent) && ROUNDINGS.some((x) => x.id === rounding) && (within === null || isWithin(within))
  );
};

/** The recipes of a stored text. Throws on what this version did not write, so that a later save does not write over it. */
export function readRecipes(text: string | null): Recipe[] {
  if (text === null) return [];
  const kept: unknown = JSON.parse(text);
  if (typeof kept !== "object" || kept === null) throw new Error("the kept recipes cannot be read");
  const { version, recipes } = kept as { version?: unknown; recipes?: unknown };
  if (version !== VERSION) throw new Error(`the kept recipes are of version ${String(version)}, which this studio does not read: they are left as they are`);
  if (!Array.isArray(recipes) || recipes.length > MOST_RECIPES || !recipes.every(isRecipe)) throw new Error("the kept recipes cannot be read");
  return recipes;
}

export const writeRecipes = (all: Recipe[]): string => JSON.stringify({ version: VERSION, recipes: all });

const same = (a: Recipe, b: Recipe) => a.name === b.name && a.of === b.of;

/** With `r` added; a name this kind of list has already, or one more than are kept, is refused. */
export function withRecipe(all: Recipe[], r: Recipe): Recipe[] {
  if (!r.name.trim()) throw new Error("give the recipe a name");
  if (!isRecipe(r)) throw new Error("this recipe cannot be kept: tick a column and type a percent first");
  if (all.some((x) => same(x, r))) throw new Error(`there is a recipe "${r.name}" already: choose another name`);
  if (all.length >= MOST_RECIPES) throw new Error(`${MOST_RECIPES} recipes are kept already: remove one first`);
  return [...all, r].sort((a, b) => a.name.localeCompare(b.name));
}

export const withoutRecipe = (all: Recipe[], r: Recipe): Recipe[] => all.filter((x) => !same(x, r));

/** The recipes for a list of the kind `of`; the columns of one that this list lacks are `missing`, so it is not applied in part. */
/** One line for a column of the preview. */
export function columnLine(c: ColumnScale, name: string): string {
  const without = c.without ? `; ${count(c.without, "row has", "rows have")} no such value` : "";
  if (c.changes === 0) return `${name}: nothing changes${without}`;
  return `${name}: ${count(c.changes, "value", "values")}${c.rounded ? `, ${c.rounded.toLocaleString("en-US")} rounded` : ""}${without}`;
}

export const recipesFor = (all: Recipe[], of: string, columns: ColumnView[]): { recipe: Recipe; missing: string[] }[] =>
  all.filter((r) => r.of === of).map((recipe) => ({ recipe, missing: [...recipe.columns, ...(recipe.within ? [recipe.within.column] : [])].filter((c) => !columns.some((x) => x.key === c)) }));
