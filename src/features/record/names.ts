// What the forms call a table's columns and numbers, put on a page of its rows: a title over each column, and the name of
// a number beside it (a faction, a skill's target). Display only: filters, sorts and edits use the keys and the numbers.
// Loaded with the first table. Pure: no React.

import type { CellView, ColumnView, GridView, RowView, Step } from "../../lib/api";
import { isId, words, type Field } from "./form.ts";
import { formOf } from "./forms.ts";
import { isPlain, STAT_FIELDS, typeWords } from "./item.ts";
import { kindColumns } from "./kindColumns.ts";
import type { OwnNames } from "../table/ownShown.ts";

type Fields = ReadonlyMap<string, Field[]>;
const forms = new Map<string, Fields>();

/** A form's fields by the column they are read from. `type`: an item's type, which decides what its numbers mean. */
function fieldsOf(typeName: string, type: number): Fields {
  const id = `${typeName}:${type}`;
  const known = forms.get(id);
  if (known) return known;
  const out = new Map<string, Field[]>();
  const add = (key: string, f: Field) => out.set(key, [...(out.get(key) ?? []), f]);
  for (const f of formOf(typeName, (path) => (path.length === 1 && path[0] === "key" ? String(type * 256) : undefined)).flatMap((g) => g.fields)) {
    const at = f.at[0];
    if (Array.isArray(at) && at.length <= 2) add(String(at[0]), f);
  }
  if (typeName === "Item") for (const [key, f] of Object.entries(STAT_FIELDS)) add(key, f);
  forms.set(id, out);
  return out;
}

/** The item types a list's filter asks for (`key@7680..7935` is type 30); none when it asks for every item. The last
 *  condition on the key is the narrowest (quick.ts puts the kind first). */
function typesAsked(filter: string): number[] {
  const keys = [...filter.matchAll(/(?:^|,)\s*key@([\d.|]+)/g)].at(-1)?.[1]?.split("|") ?? [];
  const ranges = keys.map((r) => r.split("..").map((k) => Number(k) >> 8));
  return TYPES.filter((t) => ranges.some((r) => t >= r[0]! && t <= r.at(-1)!));
}
const TYPES = Array.from({ length: 256 }, (_, type) => type);

/** What a column means for every type asked for: one name, or two ("Lapis grade / Enchant cost grade"), leaving out the
 *  types that give it no meaning; with more, its own plain name. `short`: the names a typed filter knows it by too. */
function titleFor(c: ColumnView, forms: Fields[]): { title: string | undefined; short: string[] } {
  const all = [...new Set(forms.map((form) => titleOf(c, ownFields(form, c))))];
  const said = all.filter((t) => t === undefined || !isPlain(t));
  const names = said.length === 0 ? all : said.length === 1 || (said.length === 2 && said.every(Boolean)) ? said : [titleOf(c, [])];
  const title = names[0] && names.join(" / ");
  return { title, short: names.filter((n): n is string => !!n && n !== title) };
}

const inSet = (f: Field) => f.control === "flag" && f.set !== undefined;
const hasNames = (f: Field) => f.options !== undefined || inSet(f);

/** The values inside a row its list shows (session/inside.rs `Inside`): the form of a list's rows, and the count of a list. */
const INSIDE: Record<string, string> = { levels: "Skill", gates: "Gate" };
const COUNTS: Record<string, string> = { shop_items: "Goods (count)", start_quests: "Quests it starts (count)", end_quests: "Quests it ends (count)" };
/** `levels[0].icon`: the list, the row and the field. */
const insideKey = (c: ColumnView) => (c.partOf ? /^(\w+)\[(\d+)\]\.(\w+)$/.exec(c.key) : null);
/** A value inside the row is named by the form of the row it is in: level 1's icon by the skill level's form. */
function ownFields(usual: Fields, c: ColumnView): Field[] {
  const m = insideKey(c);
  const form = m && INSIDE[m[1] as string];
  return form ? (fieldsOf(form, 0).get(m[3] as string) ?? []) : (usual.get(c.key) ?? []);
}

/** The numbers people know a row by: the parts of an item's key, and the place of a row that stores no id ("#"). */
const ID_TITLES: Record<string, string> = { type: "Type", type_id: "Type ID", item_id: "Item ID", mob_id: "Mob ID", model_id: "Model ID" };

const joined = (fields: Field[]) => fields.map((f) => f.label).join(", ");
/** A path as a filter writes it: `restore[0]`, `levels[0].level`. */
const placeOf = (path: Step[]) => path.map((s, i) => (typeof s === "number" ? `[${s}]` : i ? `.${s}` : s)).join("");

export function titleOf(c: ColumnView, fields: Field[]): string | undefined {
  if (isId(c)) return ID_TITLES[c.key];
  if (c.partOf && c.key === `${c.partOf}_count`) return COUNTS[c.partOf] ?? `${words(c.partOf)} (count)`;
  const m = insideKey(c);
  if (m?.[1] === "gates") return `Destination ${Number(m[2]) + 1}`;
  const first = fields[0];
  if (first && fields.length === 1 && (first.at[0] as Step[]).length === 1) return first.label;
  if (first?.set && fields.every((f) => f.set === first.set)) return first.set;
  if (fields.length > 1 && fields.length <= 3) return joined(fields);
  if (c.partOf && c.key.length <= 3) return c.key.toUpperCase(); // str, dex, ...
  const place = /^(grade|rate)(\d+)$/.exec(c.key); // an Episode 8 list's drop places past a server's nine
  if (place) return `${words(place[1]!)} ${place[2]}`;
  return /^(record|unknown|word)_?[0-9a-f]{2}$/.test(c.key) ? undefined : words(c.key);
}

/** What the grid writes over a column, for one named outside it (the list of unsaved changes). */
export function fieldTitle(typeName: string, key: string, partOf: string | null, itemType: number | null): string {
  const column = { key, ...(partOf && { partOf }) } as ColumnView;
  return titleOf(column, ownFields(fieldsOf(typeName, itemType ?? 256), column)) ?? key;
}

/** The names of a cell's numbers; "" when they have none. */
export function nameOf(fields: Field[], text: string): string {
  const numbers = text.split(" ");
  const on = fields.flatMap((f) => {
    const n = Number(numbers[((f.at[0] as Step[])[1] as number | undefined) ?? 0]);
    const name = f.options ? f.options.find(([v]) => v === n)?.[1] : inSet(f) && n ? f.label : undefined;
    return name && !name.startsWith("None") ? [name] : [];
  });
  if (fields[0]?.set === "Classes") return on.length === fields.length ? "All classes" : on.join(", ") || "No class";
  return on.join(", ");
}

/** The width of a number and its longest name; a list of numbers, and a long name, are cut. */
const widthFor = (fields: Field[]) => (fields.length > 1 ? 260 : Math.min(190, 48 + 6 * Math.max(...fields.map((f) => Math.max(f.label.length, ...(f.options ?? []).map((o) => o[1].length))))));

/** What items of a type are: "One-handed sword"; "" when the client has no name for it. */
function typeName(type: number, own?: OwnNames): string {
  const kind = typeWords(type, own);
  return kind === "Item" ? "" : kind;
}

/** `own`: the user's names for the types. */
export function nameView(view: GridView, filter = "", own?: OwnNames): GridView {
  if (view.kind !== "tables" && view.kind !== "structs") return view;
  const item = view.typeName === "Item";
  const asked = item ? typesAsked(filter) : [];
  // With every item shown the columns are named for a weapon, which uses the most of them.
  const forms = (asked.length ? asked : [item ? 1 : 0]).map((type) => fieldsOf(view.typeName, type));
  const usual = forms[0] as Fields;
  const order = kindColumns(asked);
  const keyAt = item ? view.columns.findIndex((c) => c.key === "key") : -1;
  const typeAt = item ? view.columns.findIndex((c) => c.key === "type" && c.partOf === "key") : -1;
  const named = view.columns.flatMap((c, i) => (["integer", "numbers"].includes(c.kind) && forms.some((form) => ownFields(form, c).some(hasNames)) ? [i] : []));
  const columns = view.columns.map((c, i): ColumnView => {
    const fields = ownFields(usual, c);
    const { title, short } = titleFor(c, forms), place = order?.indexOf(c.key) ?? -1;
    // A value inside the row has its own place: the form's places are its row's.
    const inside = !insideKey(c) && fields.length > 1 && title === joined(fields) && fields.map((f): [string, string] => [f.label, placeOf(f.at[0] as Step[])]) || (short.length > 0 && short.map((name): [string, string] => [name, c.key]));
    return { ...c, ...(title && { title }), ...(inside && { inside }), ...(place >= 0 && { place }), ...(i === typeAt ? { named: 170 } : named.includes(i) && { named: Math.max(...forms.map((form) => widthFor(ownFields(form, c)))) }) };
  });
  if (named.length === 0 && typeAt < 0) return { ...view, columns };
  const rows = view.rows.map((r): RowView => {
    const cells = [...r.cells];
    const put = (i: number, label: string, classes = false) => (cells[i] = { ...(cells[i] as CellView), label, labelState: "resolved", ...(classes && { classes }) });
    const key = Number(cells[keyAt]?.text ?? 0);
    const fields = item ? fieldsOf("Item", key >> 8) : usual;
    for (const i of named) {
      const own = ownFields(fields, view.columns[i] as ColumnView);
      if (cells[i]) put(i, nameOf(own, cells[i].text), own[0]?.set === "Classes");
    }
    if (cells[typeAt]) put(typeAt, typeName(key >> 8, own));
    return { ...r, cells };
  });
  return { ...view, columns, rows };
}
